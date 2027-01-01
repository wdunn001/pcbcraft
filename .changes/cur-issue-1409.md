---
type: fix
area: library
issues: [1409]
user_visible: true
docs: [crates/library/src/web_http.rs, apps/pcbcraft-web/src/browser_http.rs]
summary: The web distributor route records timeouts reliably and stops leaking abort timers per request.
---