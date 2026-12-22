# AI-Teaching Codex runtime

This directory owns the complete build and packaging contract for the Codex
runtime consumed by AI-Teaching. AI-Teaching pins this repository as the
`services/codex` submodule and consumes the published runtime image.
The application repository does not duplicate Rust toolchain or Cargo settings.

Build locally from the repository root:

```sh
integrations/ai-teaching/runtime/build-image.sh develop --load
```

The scratch image exposes one stable consumer interface: `/rootfs`. Consumers
copy that directory into their application image. Runtime policy,
licenses, notices, the App Server binary, toolchain version, Cargo settings and
image metadata are all versioned here. Docker caches this build independently
from the parent application's source, so only changes to this repository or its
runtime recipe require recompiling Rust.

## Teaching skills

The backend passes `--cloud-skills-url http://127.0.0.1:5001/internal/skills`
and supplies a process credential through `CODEX_SKILLS_TOKEN`. The App Server
refreshes catalog metadata on each turn and requests the selected SKILL.md
from the same service via `GET /read` with package and resource query parameters.
The backend owns the Markdown files. The standalone snapshot flag remains
available for offline consumers and cannot be combined with the remote flag.

## Scoped conversation search

In teaching mode (`CODEX_MCP_ONLY=1`) with the remote ThreadStore, the
read-only `search_threads` tool accepts a literal keyword and an optional
limit from 1 to 10. The runtime supplies the calling thread ID. A trusted
App Server client can also use `thread/search` with an active
`scopeThreadId`. Local rollout search keeps its existing defaults.

Both paths call `POST /threads/{thread_id}/search` with the store bearer
token. The host resolves the student and course, filters visible completed
messages and returns one matching message per thread. The runtime applies
the rollout excerpt rules and returns only snippets and dates to the model.
No match text is used as instructions. Inactive scopes fail closed.
