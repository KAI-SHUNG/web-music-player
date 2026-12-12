import base64
from contextlib import contextmanager
from concurrent.futures import ThreadPoolExecutor
import hashlib
import hmac
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen
from server import Authentication, DEFAULT_PASSWORD_HASH, SESSION_SECONDS, base64url


class PlayerTest(unittest.TestCase):
    def test_http_playback_contract(self):
        script = Path(__file__).with_name('server.py')
        self.assertTrue(script.is_file(), 'MP3 service has not been implemented')
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / '歌曲 #1.MP3').write_bytes(b'0123456789')
            (root / 'private.txt').write_text('secret')
            lyrics = root / 'Lyrics'
            lyrics.mkdir()
            (lyrics / '歌曲 #1.lrc').write_text('[00:01.000]你好\n[00:02.50]世界', encoding='utf-8-sig')
            with socket.socket() as sock:
                sock.bind(('127.0.0.1', 0))
                port = sock.getsockname()[1]
            process = subprocess.Popen([sys.executable, str(script), folder,
                                        '--bind', '127.0.0.1', '--port', str(port), '--password', 'test-password'],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            base = f'http://127.0.0.1:{port}'
            token = None
            def get(path, headers=None, method='GET'):
                headers = dict(headers or {})
                if token:
                    headers['Authorization'] = 'Bearer ' + token
                try:
                    response = urlopen(Request(base + path, headers=headers, method=method), timeout=2)
                except HTTPError as error:
                    response = error
                with response:
                    return response.status, response.headers, response.read()
            try:
                for _ in range(100):
                    try:
                        status, _, _ = get('/')
                        break
                    except URLError:
                        if process.poll() is not None:
                            self.fail('Server exited before accepting requests')
                        time.sleep(0.05)
                else:
                    self.fail('Server did not start')
                self.assertEqual(status, 200)
                challenge = json.loads(get('/api/auth/challenge')[2])
                key = hashlib.pbkdf2_hmac('sha256', b'test-password', bytes.fromhex(challenge['salt']), challenge['iterations'])
                proof = hmac.new(key, challenge['nonce'].encode(), 'sha256').hexdigest()
                with urlopen(Request(base + '/api/auth/login', data=json.dumps({
                        'nonce': challenge['nonce'], 'proof': proof}).encode(),
                        headers={'Content-Type': 'application/json'})) as response:
                    token = json.load(response)['token']
                status, library_headers, body = get('/api/tracks')
                self.assertEqual(status, 200)
                self.assertTrue(library_headers.get('X-Library-Id'))
                tracks = json.loads(body)
                self.assertEqual([t['name'] for t in tracks], ['歌曲 #1.MP3'])
                url = tracks[0]['url']
                status, headers, body = get(url)
                self.assertEqual((status, body), (200, b'0123456789'))
                self.assertEqual(headers['Content-Type'], 'audio/mpeg')
                for value, expected, content_range in [
                    ('bytes=2-5', b'2345', 'bytes 2-5/10'),
                    ('bytes=7-', b'789', 'bytes 7-9/10'),
                    ('bytes=-3', b'789', 'bytes 7-9/10'),
                    ('bytes=8-100', b'89', 'bytes 8-9/10')]:
                    with self.subTest(range=value):
                        status, headers, body = get(url, {'Range': value})
                        self.assertEqual((status, body), (206, expected))
                        self.assertEqual(headers['Content-Range'], content_range)
                for value in ['bytes=10-', 'bytes=5-2', 'bytes=-0']:
                    self.assertEqual(get(url, {'Range': value})[0], 416)
                status, headers, body = get(url, method='HEAD')
                self.assertEqual((status, headers['Content-Length'], body), (200, '10', b''))
                for path in ['/media/..%2Fsecret.mp3', '/media/private.txt', '/server.py']:
                    self.assertEqual(get(path)[0], 404)
                (root / 'new.mp3').write_bytes(b'abc')
                self.assertEqual(len(json.loads(get('/api/tracks')[2])), 2)
                lyric_url = url.replace('/media/', '/lyrics/')
                status, headers, body = get(lyric_url)
                self.assertEqual(status, 200)
                self.assertEqual(body.decode('utf-8').splitlines(), ['[00:01.000]你好', '[00:02.50]世界'])
                self.assertEqual(headers['Content-Type'], 'text/plain; charset=utf-8')
                self.assertEqual(get(lyric_url, method='HEAD')[2], b'')
                (lyrics / '歌曲 #1.lrc').write_bytes('[00:01.00]中文歌词'.encode('gb18030'))
                self.assertEqual(get(lyric_url)[2].decode('utf-8'), '[00:01.00]中文歌词')
                self.assertEqual(get('/lyrics/new.mp3')[0], 404)
                (lyrics / 'new.translation.lrc').write_text('[00:01.00]prefix', encoding='utf-8')
                self.assertEqual(get('/lyrics/new.mp3')[2], b'[00:01.00]prefix')
                (lyrics / 'new.other.lrc').write_text('ambiguous', encoding='utf-8')
                self.assertEqual(get('/lyrics/new.mp3')[0], 404, 'Ambiguous prefix must not guess')
                (root / 'double.mp3.mp3').write_bytes(b'abc')
                (lyrics / 'double.lrc').write_text('[00:00]double suffix', encoding='utf-8')
                self.assertEqual(get('/lyrics/double.mp3.mp3')[2], b'[00:00]double suffix')
                (root / 'prefix.mp3').write_bytes(b'abc')
                (lyrics / 'prefix翻译版.lrc').write_text('[00:00]unique prefix', encoding='utf-8')
                self.assertEqual(get('/lyrics/prefix.mp3')[2], b'[00:00]unique prefix')
                (root / 'Song.mp3').write_bytes(b'abc')
                (lyrics / 'Song.lrc').write_text('[00:00]literal', encoding='utf-8')
                (lyrics / 'song.lrc').write_text('[00:00]different case', encoding='utf-8')
                if len([p for p in lyrics.iterdir() if p.stem.casefold() == 'song']) == 2:
                    self.assertEqual(get('/lyrics/Song.mp3')[2], b'[00:00]literal')
                for path in ['/lyrics/..%2Fprivate.txt', '/lyrics/private.txt', '/lyrics/missing.mp3']:
                    self.assertEqual(get(path)[0], 404)
                (root / 'link.mp3').write_bytes(b'abc')
                try:
                    (lyrics / 'link.lrc').symlink_to(root / 'private.txt')
                except OSError:
                    pass  # Windows may require an extra privilege for symlinks.
                else:
                    self.assertEqual(get('/lyrics/link.mp3')[0], 404)
            finally:
                process.terminate()
                process.wait(timeout=5)


@contextmanager
def running_server(folder, flags=(), env=None):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    process_env = {k: v for k, v in os.environ.items()
                   if k not in ('MUSIC_PLAYER_PASSWORD', 'MUSIC_PLAYER_PASSWORD_HASH')}
    process_env.update(env or {})
    process = subprocess.Popen([sys.executable, str(Path(__file__).with_name('server.py')),
                                str(folder), '--bind', '127.0.0.1', '--port', str(port), *flags],
                               env=process_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    def request(path, method='GET', data=None, headers=None):
        if data is not None and not isinstance(data, bytes):
            data = json.dumps(data).encode()
        try:
            response = urlopen(Request(f'http://127.0.0.1:{port}' + path, data=data,
                                      method=method, headers=headers or {}), timeout=3)
        except HTTPError as error:
            response = error
        with response:
            return response.status, response.headers, response.read()
    try:
        for _ in range(100):
            try:
                request('/')
                break
            except URLError:
                if process.poll() is not None:
                    raise AssertionError('Server exited before startup')
                time.sleep(0.03)
        else:
            raise AssertionError('Server did not start')
        yield request
    finally:
        process.terminate()
        process.wait(timeout=5)


def login(request, password):
    challenge = json.loads(request('/api/auth/challenge')[2])
    key = hashlib.pbkdf2_hmac('sha256', password.encode(), bytes.fromhex(challenge['salt']), challenge['iterations'])
    data = {'nonce': challenge['nonce'], 'proof': hmac.new(key, challenge['nonce'].encode(), 'sha256').hexdigest()}
    return request('/api/auth/login', 'POST', data), data


class AuthTest(unittest.TestCase):
    def test_authentication_contract(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'song.mp3').write_bytes(b'0123456789')
            (root / 'Lyrics').mkdir()
            (root / 'Lyrics/song.lrc').write_text('[00:00]song')
            with running_server(root, ['--password', '密码🔑']) as request:
                self.assertEqual(request('/')[0], 200)
                status, headers, body = request('/api/auth/status')
                self.assertEqual((status, json.loads(body)), (200, {'authenticated': False, 'expiresAt': None}))
                self.assertEqual(headers['Cache-Control'], 'no-store')
                for route in ['/api/tracks', '/media/song.mp3', '/lyrics/song.mp3']:
                    for method in ['GET', 'HEAD']:
                        status, headers, body = request(route, method)
                        self.assertEqual(status, 401)
                        self.assertEqual(headers['Cache-Control'], 'no-store')
                        self.assertEqual(body, b'' if method == 'HEAD' else b'{"error":"unauthorized"}')
                self.assertEqual(login(request, 'wrong')[0][0], 401)
                result, proof = login(request, '密码🔑')
                status, headers, body = result
                self.assertEqual(status, 200)
                session = json.loads(body)
                self.assertTrue(session['ok'])
                self.assertGreater(session['expiresAt'], time.time() * 1000)
                cookie = headers['Set-Cookie']
                for part in ['HttpOnly', 'SameSite=Lax', 'Path=/', 'Max-Age=2592000']:
                    self.assertIn(part, cookie)
                self.assertEqual(request('/api/auth/login', 'POST', proof)[0], 401)
                for auth in [{'Cookie': cookie.split(';')[0]}, {'Authorization': 'Bearer ' + session['token']}]:
                    for route in ['/api/tracks', '/media/song.mp3', '/lyrics/song.mp3']:
                        for method in ['GET', 'HEAD']:
                            self.assertEqual(request(route, method, headers=auth)[0], 200)
                    status, headers, body = request('/api/auth/status', headers=auth)
                    self.assertTrue(json.loads(body)['authenticated'])
                self.assertIn('mp3_session=', headers['Set-Cookie'], 'Bearer status must restore audio cookie')
                bearer = {'Authorization': 'Bearer ' + session['token']}
                self.assertEqual(request('/media/song.mp3', headers={**bearer, 'Range': 'bytes=2-4'})[2], b'234')
                self.assertIn('Max-Age=0', request('/api/auth/logout', 'POST')[1]['Set-Cookie'])
                self.assertEqual(request('/api/tracks', headers={'Authorization': 'Bearer ' + session['token'] + 'x'})[0], 401)
                for data in [b'{', b'[]', b'null', b'{"nonce": [], "proof": {}}']:
                    self.assertEqual(request('/api/auth/login', 'POST', data)[0], 400)
                self.assertEqual(request('/api/auth/login', 'POST', {'nonce': '\ud800', 'proof': '0' * 64})[0], 401)
                self.assertEqual(request('/api/auth/login', 'POST', b'[' * 1100 + b']' * 1100)[0], 400)
                self.assertEqual(request('/api/auth/login', 'POST', b'x' * 4097)[0], 413)
            with running_server(root, ['--password', '密码🔑']) as request:
                self.assertEqual(request('/api/tracks', headers=bearer)[0], 200, 'Session must survive restart')
            with running_server(root, ['--password', 'changed']) as request:
                self.assertEqual(request('/api/tracks', headers=bearer)[0], 401)
            with tempfile.TemporaryDirectory() as other:
                with running_server(other, ['--password', '密码🔑']) as request:
                    self.assertEqual(request('/api/tracks', headers=bearer)[0], 401)

    def test_configuration(self):
        salt = '0123456789abcdef0123456789abcdef'
        encoded = 'pbkdf2_sha256$10000$' + salt + '$' + hashlib.pbkdf2_hmac(
            'sha256', b'hash-password', bytes.fromhex(salt), 10000).hex()
        cases = [([], {}, 'music-player'),
                 ([], {'MUSIC_PLAYER_PASSWORD': 'env-password'}, 'env-password'),
                 ([], {'MUSIC_PLAYER_PASSWORD_HASH': encoded}, 'hash-password'),
                 (['--password-hash', encoded], {}, 'hash-password'),
                 (['--password', 'cli-password'], {'MUSIC_PLAYER_PASSWORD_HASH': encoded}, 'cli-password'),
                 (['--password-hash', encoded], {'MUSIC_PLAYER_PASSWORD': 'env-password'}, 'hash-password')]
        with tempfile.TemporaryDirectory() as folder:
            for flags, env, password in cases:
                with self.subTest(flags=flags, env=env), running_server(folder, flags, env) as request:
                    self.assertEqual(login(request, password)[0][0], 200)

    def test_failed_login_limit(self):
        with tempfile.TemporaryDirectory() as folder, running_server(folder, ['--password', 'test']) as request:
            for _ in range(10):
                self.assertEqual(login(request, 'wrong')[0][0], 401)
            self.assertEqual(login(request, 'test')[0][0], 429)

    def test_expiry_bounds_and_concurrent_replay(self):
        auth = Authentication(DEFAULT_PASSWORD_HASH, 'library')
        with patch('server.time.monotonic', return_value=100):
            challenge = auth.challenge()
            proof = hmac.new(auth.derived_key, challenge['nonce'].encode(), 'sha256').hexdigest()
        with patch('server.time.monotonic', return_value=221):
            self.assertEqual(auth.login('ip', challenge['nonce'], proof), (401, {'error': 'invalid_challenge'}))
        challenge = auth.challenge()
        proof = hmac.new(auth.derived_key, challenge['nonce'].encode(), 'sha256').hexdigest()
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: auth.login('other-ip', challenge['nonce'], proof), range(2)))
        self.assertEqual(sorted(status for status, _ in results), [200, 401])
        token = next(body['token'] for status, body in results if status == 200)
        self.assertIsNotNone(auth.verify(token))
        with patch('server.time.time', return_value=time.time() + SESSION_SECONDS + 1):
            self.assertIsNone(auth.verify(token))
        for token in ['', 'invalid', '.', 'a.b.c', '☃.x', 'x' * 2049]:
            self.assertIsNone(auth.verify(token))
        for _ in range(1030):
            auth.challenge()
        self.assertLessEqual(len(auth.challenges), 1024)
        for _ in range(10):
            auth.login('limited', 'missing', '0' * 64)
        self.assertEqual(auth.login('limited', 'missing', '0' * 64)[0], 429)
        with patch('server.time.monotonic', return_value=time.monotonic() + 301):
            self.assertEqual(auth.login('limited', 'missing', '0' * 64)[0], 401)

    def test_invalid_hashes(self):
        for encoded in ['', 'plain-password', DEFAULT_PASSWORD_HASH.replace('$10000$', '$0$'),
                        DEFAULT_PASSWORD_HASH.replace('$10000$', '$1000001$'), DEFAULT_PASSWORD_HASH[:-1]]:
            with self.subTest(encoded=encoded), self.assertRaises(ValueError):
                Authentication(encoded, 'library')


if __name__ == '__main__':
    unittest.main()
