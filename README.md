<div align="center">
  <img src="crates/protide/assets/protide-logo.png" alt="Protide" width="120" />

  # Protide

  ![Build](https://img.shields.io/github/actions/workflow/status/dreygur/protide/release.yml?branch=main&label=build)
  ![License](https://img.shields.io/badge/license-MIT-blue)
  ![Rust](https://img.shields.io/badge/built%20with-Rust-orange)

  [Issues](https://github.com/dreygur/protide/issues) • [Releases](https://github.com/dreygur/protide/releases)
</div>

---

![Protide screenshot](screenshot.png)

## What is Protide?

Protide is a native desktop API testing tool built with **Rust** and [GPUI](https://github.com/zed-industries/zed) - Zed's GPU-accelerated UI framework. It supports HTTP, GraphQL, WebSocket, gRPC, tRPC, and Socket.IO from a single interface.

It ships with a language server (`protide-lsp`) for `.http` files, an MCP server for AI tool integration, and a Zed extension with tree-sitter syntax highlighting.

```bash
cargo install --git https://github.com/dreygur/protide protide-lsp
```

## Features

**Protocols**
- HTTP/HTTPS - GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS
- GraphQL - query/variables editor with syntax highlighting
- WebSocket - connect/disconnect, send messages, history
- gRPC - proto loading, service/method selection, all streaming types
- tRPC - query and mutation procedures
- Socket.IO - full event support

**Request Editor**
- URL input with method selector
- Headers, query params, body (JSON, Raw, XML, Form, Binary)
- Authentication - Bearer, Basic, API Key (header or query)
- Environment variables with `{{variable}}` substitution
- Code generation - cURL, Python, JavaScript, Go, Rust

**Collections & Storage**
- File-based collections (folders = collections, `.http` files = requests)
- Request history panel
- Import: cURL, Postman, Bruno, OpenAPI/Swagger
- Export: Markdown

**Scripting & Testing**
- JavaScript pre/post-request scripts (via [rquickjs](https://github.com/DelSkayn/rquickjs))
- Test assertions with `expect()` API
- Request chaining via JSONPath + `# @set` annotations

**Mock Server**
- Local HTTP mock server with configurable routes
- Record/proxy mode - forwards to real server, captures responses as static routes

**Collaboration**
- CRDT-based local-first sync (LWW registers, Lamport timestamps)
- P2P via [libp2p](https://libp2p.io/) - mDNS discovery + Gossipsub
- Bring-your-own-backend file sync (Dropbox, Google Drive, GitHub)
- PAKE secure pairing for LAN peers

**Tooling**
- **LSP** (`protide-lsp`) - hover, completion, diagnostics, formatting, semantic tokens, rename, code actions for `.http` files
- **MCP server** (`protide-mcp`) - JSON-RPC 2.0 over stdio, exposes `send_request` tool for AI assistants
- **Zed extension** - syntax highlighting with tree-sitter, LSP integration

## Installation

Every [release](https://github.com/dreygur/protide/releases/latest) ships a macOS
`.dmg` (Apple Silicon) and Linux `.tar.gz`, `.deb` and `.rpm` packages (`x86_64`).
Anything else builds from source. The
[installation guide](https://dreygur.js.org/protide/docs/getting-started/installation)
has every option in detail.

### macOS

With Homebrew. This installs `Protide.app` and puts `protide` on your PATH. The
cask lives in this repo, so tap it by URL. Homebrew asks you to trust a third
party tap once before it installs from it:

```bash
brew tap dreygur/protide https://github.com/dreygur/protide
brew trust dreygur/protide
brew install --cask dreygur/protide/protide
```

The cask clears the quarantine flag, so the app opens without a Gatekeeper prompt.

Or download `protide-<tag>-macos-arm64.dmg` from the release and drag **Protide**
into `/Applications`. The `.dmg` is signed ad hoc, not notarized, so macOS
quarantines it. First launch needs right click, **Open**, or:

```bash
xattr -dr com.apple.quarantine /Applications/Protide.app
```

### Linux

Install script (downloads the release tarball into `/usr/local/bin`):

```bash
curl -fsSL https://raw.githubusercontent.com/dreygur/protide/main/install.sh | bash
```

Or with Homebrew (`x86_64`). The same cask as macOS; on Linux it puts `protide` on your PATH:

```bash
brew tap dreygur/protide https://github.com/dreygur/protide
brew trust dreygur/protide
brew install --cask dreygur/protide/protide
```

Or a package from the release:

```bash
sudo apt install ./protide-<tag>-amd64.deb     # Debian, Ubuntu
sudo dnf install ./protide-<tag>-x86_64.rpm    # Fedora, RHEL
```

### Build from source

```bash
git clone https://github.com/dreygur/protide
cd protide
make deps        # Ubuntu/Debian system libraries; macOS needs only Xcode tools
make release
./target/release/protide
```

macOS only reads an app icon from a `.app` bundle, so build one to get the
Protide icon in the Dock and Finder:

```bash
make bundle-mac        # target/Protide.app
open target/Protide.app
```

### LSP

```bash
cargo install --git https://github.com/dreygur/protide protide-lsp
```

**Zed:** Install the *Protide HTTP* dev extension from `extensions/zed/`.

## .http File Format

```http
### List posts
# @name list-posts
# @description Fetch all posts from the API
# @protocol http

GET {{base_url}}/posts
Authorization: Bearer {{token}}

> {%
  pm.test("Status is 200", () => {
    expect(response.status).toBe(200);
  });
%}
```

| Annotation | Description |
|---|---|
| `# @name` | Request name (used for chaining) |
| `# @description` | Human-readable description |
| `# @protocol` | Protocol hint (`http`, `graphql`, `ws`, `grpc`) |
| `# @set var = $.path` | Extract response value into variable |
| `# @depends name` | Declare dependency on another named request |
| `# @tests` | Inline test block |

## License

MIT
