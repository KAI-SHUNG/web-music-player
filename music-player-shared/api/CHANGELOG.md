# MusicPlayer API Changelog

## v1.0.0 (Unreleased)

- Initial `/api/v1` contract defined in `music-protocol`:
  - System: `/healthz`, `/readyz`, `/meta`, `/openapi.json`
  - Auth & Sessions: `/auth/login`, `/auth/session`, `/auth/logout`, `/sessions`, `/tokens`, `/media/token`
  - Library & Media: `/tracks`, `/tracks/{id}`, `/library/refresh`, `/tracks/{id}/stream`, `/tracks/{id}/cover`, `/tracks/{id}/lyrics`
  - Playback State & Realtime: `/state`, `/events/ticket`, `/events`, `/settings`
