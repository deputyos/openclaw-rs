# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-16

First tagged release.

### Added

- Rust workspace implementing the OpenClaw core: `openclaw-core` (types, config, events, secrets, auth), `openclaw-ipc`, `openclaw-providers` (Anthropic and OpenAI with streaming), `openclaw-agents` (runtime, sandbox, workflow, tools), `openclaw-channels`, `openclaw-gateway` (axum HTTP/WS server with JSON-RPC), `openclaw-plugins` and `openclaw-cli`.
- `openclaw-ui`, a Vue 3 web dashboard embedded in the gateway.
- `openclaw-node`, napi-rs bindings for Node.js.
- Documentation site under `documentation/`, plus LICENSE, CONTRIBUTING and SECURITY files.

### Security

- Gateway hardening. Upgrading is recommended for anyone running the gateway.

[Unreleased]: https://github.com/deputyos/openclaw-rs/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/deputyos/openclaw-rs/releases/tag/v0.1.1
