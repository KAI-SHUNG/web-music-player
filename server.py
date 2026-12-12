#!/usr/bin/env python3
"""Serve a folder of MP3 files. Python 3.8+, no dependencies."""
import argparse
import base64
import hashlib
import hmac
import json
import os
import secrets
import threading
import time
from http.cookies import SimpleCookie, CookieError
from functools import partial
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
from urllib.parse import quote, unquote, urlsplit


DEFAULT_PASSWORD_HASH = ('pbkdf2_sha256$10000$ec11c864de64bd0aa4a19e5dca298b72$'
                         'e84413e379c017c24195699ef09652b0e112c228302944e88c417a43ee6e6552')
SESSION_SECONDS = 30 * 24 * 60 * 60


def base64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b'=').decode('ascii')


class Authentication:
    """Shared by handler threads; never retain or log plaintext passwords."""
    def __init__(self, encoded, library_id):
        match = re.fullmatch(r'pbkdf2_sha256\$([0-9]{1,7})\$([0-9a-fA-F]{32,128})\$([0-9a-fA-F]{64})', encoded)
        if not match or len(match[2]) % 2 or not 1 <= int(match[1]) <= 1000000:
            raise ValueError('Invalid password hash; expected pbkdf2_sha256$iterations$salt_hex$derived_hex '
                             '(1–1000000 iterations, 16–64 byte salt, 32 byte derived key)')
        self.iterations = int(match[1])
        self.salt = match[2].lower()
        self.derived_key = bytes.fromhex(match[3])
        self.signing_key = hmac.digest(self.derived_key, ('music-player/session/v1/' + library_id).encode(), 'sha256')
        self.challenges = {}
        self.failures = {}
        self.lock = threading.Lock()

    def challenge(self):
        now = time.monotonic()
        with self.lock:
            self.challenges = {nonce: exp for nonce, exp in self.challenges.items() if exp > now}
            if len(self.challenges) >= 1024:
                del self.challenges[next(iter(self.challenges))]
            nonce = secrets.token_hex(16)
            self.challenges[nonce] = now + 120
        return {'nonce': nonce, 'salt': self.salt, 'iterations': self.iterations}

    def login(self, ip, nonce, proof):
        now = time.monotonic()
        with self.lock:
            # Bound both maps and use monotonic time for transient limits.
            self.failures = {addr: [t for t in times if t > now - 300]
                             for addr, times in self.failures.items() if times[-1] > now - 300}
            expires = self.challenges.pop(nonce, 0)  # Atomic one-time consumption, including limited attempts.
            if len(self.failures.get(ip, [])) >= 10:
                return 429, {'error': 'too_many_attempts'}
            error = 'invalid_challenge' if expires <= now else None
            expected = hmac.new(self.derived_key, nonce.encode(), 'sha256').hexdigest() if not error else ''
            if error or not re.fullmatch(r'[0-9a-fA-F]{64}', proof) or not hmac.compare_digest(expected, proof.lower()):
                if ip not in self.failures and len(self.failures) >= 4096:
                    # Fail closed instead of evicting an active rate limit.
                    return 429, {'error': 'too_many_attempts'}
                self.failures.setdefault(ip, []).append(now)
                return 401, {'error': error or 'invalid_password'}
            self.failures.pop(ip, None)
        issued = int(time.time())
        payload = base64url(json.dumps({'iat': issued, 'exp': issued + SESSION_SECONDS}, separators=(',', ':')).encode())
        token = payload + '.' + base64url(hmac.digest(self.signing_key, payload.encode(), 'sha256'))
        return 200, {'ok': True, 'token': token, 'expiresAt': (issued + SESSION_SECONDS) * 1000}

    def verify(self, token):
        try:
            if len(token) > 2048:
                return None
            payload, signature = token.split('.')
            expected = base64url(hmac.digest(self.signing_key, payload.encode('ascii'), 'sha256'))
            if not hmac.compare_digest(expected, signature):
                return None
            data = json.loads(base64.urlsafe_b64decode(payload + '=' * (-len(payload) % 4)))
            issued, expires = data['iat'], data['exp']
            if (type(issued) is int and type(expires) is int
                    and issued <= time.time() < expires and expires - issued == SESSION_SECONDS):
                return expires * 1000
        except (ValueError, KeyError, TypeError, UnicodeError):
            pass
        return None


class PlayerHandler(BaseHTTPRequestHandler):
    def __init__(self, *args, music_dir, auth, lyrics_dir=None, **kwargs):
        self.auth = auth
        self.music_dir = music_dir
        self.lyrics_dir = (lyrics_dir or music_dir / 'Lyrics').resolve()
        self.library_id = hashlib.sha256(str(music_dir).encode('utf-8')).hexdigest()[:20]
        super().__init__(*args, **kwargs)

    def do_HEAD(self):
        self.serve(head=True)

    def do_GET(self):
        self.serve(head=False)

    def reply(self, data, content_type, head=False, status=200, cookie=None):
        self.send_response(status)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(data)))
        self.send_header('Cache-Control', 'no-store')
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('X-Library-Id', self.library_id)
        if cookie:
            self.send_header('Set-Cookie', cookie)
        self.end_headers()
        if not head:
            self.wfile.write(data)

    def json_reply(self, data, status=200, head=False, cookie=None):
        self.reply(json.dumps(data, separators=(',', ':')).encode(), 'application/json; charset=utf-8', head, status, cookie)

    def session_cookie(self, token='', max_age=SESSION_SECONDS):
        return f'mp3_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}'

    def session(self):
        tokens = []
        authorization = self.headers.get('Authorization', '')
        if authorization.lower().startswith('bearer '):
            tokens.append(authorization[7:].strip())
        try:
            cookies = SimpleCookie(self.headers.get('Cookie', ''))
            if 'mp3_session' in cookies:
                tokens.append(cookies['mp3_session'].value)
        except CookieError:
            pass
        for token in tokens:
            expires = self.auth.verify(token)
            if expires is not None:
                return token, expires
        return None, None

    def do_POST(self):
        route = urlsplit(self.path).path
        if route == '/api/auth/logout':
            self.json_reply({'ok': True}, cookie=self.session_cookie(max_age=0))
            return
        if route != '/api/auth/login':
            self.json_reply({'error': 'not_found'}, 404)
            return
        try:
            length = int(self.headers.get('Content-Length', '0'))
            if length > 4096:
                self.json_reply({'error': 'body_too_large'}, 413)
                return
            if length <= 0 or self.headers.get('Transfer-Encoding'):
                raise ValueError('Invalid body framing')
            data = json.loads(self.rfile.read(length))
            if (not isinstance(data, dict) or not isinstance(data.get('nonce'), str)
                    or not isinstance(data.get('proof'), str)):
                raise ValueError('Invalid login body')
        except (ValueError, UnicodeError, RecursionError):
            self.json_reply({'error': 'invalid_request'}, 400)
            return
        status, result = self.auth.login(self.client_address[0], data['nonce'], data['proof'])
        self.json_reply(result, status, cookie=self.session_cookie(result['token']) if status == 200 else None)

    def is_track(self, path):
        # Only immediate files inside the selected folder; reject escaping symlinks.
        return (path.suffix.lower() == '.mp3' and path.is_file()
                and path.resolve().parent == self.music_dir)

    def find_lyrics(self, track):
        if not self.lyrics_dir.is_dir():
            return None
        files = [p for p in self.lyrics_dir.iterdir()
                 if p.suffix.lower() == '.lrc' and p.is_file()
                 and p.resolve().parent == self.lyrics_dir]
        stems = [track.stem]
        while stems[-1].casefold().endswith('.mp3'):
            stems.append(stems[-1][:-4])
        for stem in stems:
            literal = [p for p in files if p.name == stem + '.lrc']
            if literal:
                return literal[0]
            exact = [p for p in files if p.stem.casefold() == stem.casefold()]
            if len(exact) == 1:
                return exact[0]
        # Prefer exact names; accept an unambiguous suffixed lyric filename.
        for stem in stems:
            matches = [p for p in files if p.stem.casefold().startswith(stem.casefold())]
            if len(matches) == 1:
                return matches[0]
        return None

    def serve(self, head):
        try:
            route = urlsplit(self.path).path
            if route == '/api/tracks' or route.startswith(('/media/', '/lyrics/')):
                if self.session()[0] is None:
                    self.json_reply({'error': 'unauthorized'}, 401, head)
                    return
            if route == '/':
                self.reply(Path(__file__).with_name('index.html').read_bytes(),
                           'text/html; charset=utf-8', head)
            elif route == '/api/auth/status':
                token, expires = self.session()
                self.json_reply({'authenticated': token is not None, 'expiresAt': expires}, head=head,
                                cookie=self.session_cookie(token, max(0, int(expires / 1000 - time.time()))) if token else None)
            elif route == '/api/auth/challenge':
                self.json_reply(self.auth.challenge(), head=head)
            elif route == '/api/tracks':
                tracks = [{'name': p.name, 'url': '/media/' + quote(p.name, safe='')}
                          for p in sorted(self.music_dir.iterdir(), key=lambda p: p.name.casefold())
                          if self.is_track(p)]
                self.reply(json.dumps(tracks, ensure_ascii=False).encode('utf-8'),
                           'application/json; charset=utf-8', head)
            elif route.startswith(('/media/', '/lyrics/')):
                name = unquote(route.split('/', 2)[2])
                if '/' in name or '\\' in name or not name:
                    self.send_error(404)
                    return
                path = self.music_dir / name
                if not self.is_track(path):
                    self.send_error(404)
                    return
                if route.startswith('/media/'):
                    self.stream(path, head)
                else:
                    lyric = self.find_lyrics(path)
                    if lyric is None:
                        self.send_error(404)
                        return
                    raw = lyric.read_bytes()
                    try:
                        text = raw.decode('utf-8-sig')
                    except UnicodeDecodeError:
                        text = raw.decode('gb18030', errors='replace')
                    self.reply(text.encode('utf-8'), 'text/plain; charset=utf-8', head)
            else:
                self.send_error(404)
        except (BrokenPipeError, ConnectionResetError):
            pass  # Normal when seeking or switching tracks.
        except (FileNotFoundError, PermissionError):
            self.send_error(404)

    def stream(self, path, head):
        with path.open('rb') as audio:
            size = audio.seek(0, 2)
            start, end, status = 0, size - 1, 200
            value = self.headers.get('Range', '') if not head else ''
            match = re.fullmatch(r'bytes=(\d*)-(\d*)', value)
            # Ignore unsupported/multiple ranges and send a complete 200 response.
            if match and any(match.groups()):
                first, last = match.groups()
                if first:
                    start = int(first)
                    end = min(int(last), size - 1) if last else size - 1
                else:
                    start = max(0, size - int(last))
                if start >= size or start > end:
                    self.send_response(416)
                    self.send_header('Content-Range', f'bytes */{size}')
                    self.send_header('Content-Length', '0')
                    self.end_headers()
                    return
                status = 206
            length = max(0, end - start + 1)
            self.send_response(status)
            self.send_header('Content-Type', 'audio/mpeg')
            self.send_header('Accept-Ranges', 'bytes')
            self.send_header('Content-Length', str(length))
            self.send_header('Cache-Control', 'no-store')
            self.send_header('X-Content-Type-Options', 'nosniff')
            if status == 206:
                self.send_header('Content-Range', f'bytes {start}-{end}/{size}')
            self.end_headers()
            if head:
                return
            audio.seek(start)
            while length:
                chunk = audio.read(min(length, 64 * 1024))
                if not chunk:
                    break
                self.wfile.write(chunk)
                length -= len(chunk)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folder', type=Path, help='MP3 folder (not recursive)')
    parser.add_argument('--port', type=int, default=8080)
    parser.add_argument('--bind', default='0.0.0.0')
    parser.add_argument('--lyrics-dir', type=Path, help='LRC folder; default: <music folder>/Lyrics')
    passwords = parser.add_mutually_exclusive_group()
    passwords.add_argument('--password', help='Access password (prefer MUSIC_PLAYER_PASSWORD to hide process arguments)')
    passwords.add_argument('--password-hash', help='pbkdf2_sha256$iterations$salt_hex$derived_hex')
    args = parser.parse_args()
    folder = args.folder.expanduser().resolve()
    if not folder.is_dir():
        parser.error('Folder does not exist: ' + str(folder))
    lyrics_dir = args.lyrics_dir.expanduser().resolve() if args.lyrics_dir else folder / 'Lyrics'
    library_id = hashlib.sha256(str(folder).encode('utf-8')).hexdigest()[:20]
    # CLI configuration wins as a whole, even over the other environment option.
    password, encoded = args.password, args.password_hash
    if password is None and encoded is None:
        encoded = os.environ.get('MUSIC_PLAYER_PASSWORD_HASH')
        password = None if encoded is not None else os.environ.get('MUSIC_PLAYER_PASSWORD')
    default_password = password is None and encoded is None
    if password is not None:
        if not password:
            parser.error('Access password must not be empty')
        # A public, per-library salt remains stable without saving a plaintext secret.
        salt = hashlib.sha256(('music-player/password-salt/v1/' + library_id).encode()).digest()[:16]
        derived = hashlib.pbkdf2_hmac('sha256', password.encode('utf-8'), salt, 10000)
        encoded = f'pbkdf2_sha256$10000${salt.hex()}${derived.hex()}'
        args.password = password = None
    try:
        auth = Authentication(encoded if encoded is not None else DEFAULT_PASSWORD_HASH, library_id)
    except ValueError as error:
        parser.error(str(error))
    handler = partial(PlayerHandler, music_dir=folder, lyrics_dir=lyrics_dir, auth=auth)
    with ThreadingHTTPServer((args.bind, args.port), handler) as server:
        print(f'MP3 folder: {folder}', flush=True)
        print(f'Listening on http://{args.bind}:{server.server_port}', flush=True)
        if default_password:
            print('Using the built-in default password. Customize it with --password or MUSIC_PLAYER_PASSWORD.', flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == '__main__':
    main()
