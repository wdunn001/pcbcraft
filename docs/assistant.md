# Assistant backends

## Model endpoint backend

Connections in Settings store a URL and a key name. The key itself lives in a
`ModelKeyStore` that the shell supplies (`crates/assistant/src/provider.rs`). The
`pcbcraft-assistant` crate runs the HTTP tool loop and forwards calls through the
gate in the shell.

## Providers and key stores (desktop and browser)

The model side is two small traits, so the pane never asks which shell it runs in:
`ModelKeyStore` (get, set and clear a named key; a `Key` prints as "(key)") and
`ModelProvider` (send one chat request with the tool list, get the reply through a
callback). `CloudProvider` is the endpoint-with-a-key provider; it sends through a
`Transport`. `ProviderBackend` drives any provider one step per frame with no thread,
so it runs where threads do not exist.

| Shell | Keys | Requests | Web API behind it |
| --- | --- | --- | --- |
| Desktop | system keychain | blocking HTTP on a thread (`ApiBackend`, streams) | none |
| Browser | `localStorage` under `pcbcraft.assistant.key.<name>` | `fetch`, CORS mode, no credentials | Web Storage, Fetch |
| Tests | `MemKeys` | `MemProvider` or a canned `Transport` | none |

In the browser the key sits in page storage, where any script of the page can read
it. Settings says so in one line. The server must allow cross-origin requests from the
page; a server that does not shows the plain "did not answer" reason. Settings lists
"Local model in the browser (WebGPU)" and "WebMCP" as kinds that are not built yet.

Left for later slices: Test for a browser connection (it needs the same transport),
streaming replies in the browser (`fetch` body streams), keys in IndexedDB wrapped with
Web Crypto, and the two kinds above. Heavy work such as a local model belongs in a Web
Worker so the page stays responsive.

## Knowledge retrieval

Assistant preferences may hold one retrieval endpoint URL and a key in the keychain (id
`retrieval`). Test must find `search_knowledge` on that server before the desktop API
backend offers the tool. Answers can list sources; http(s) links open from the transcript.
The browser provider backend does not call retrieval yet.

## Coding agent backend (ACP)

Desktop only. The user picks a program that speaks the
[Agent Client Protocol](https://agentclientprotocol.com) on stdin and stdout.
PCBCraft starts it as a child process, declares that file and terminal access stay
off, and gives the agent one stdio MCP server:

`pcbcraft-cli mcp --connect 127.0.0.1:PORT --token TOKEN` named `pcbcraft-app`.

Implementation lives in `crates/assistant/src/acp/` (protocol, process management,
discovery, and `AcpBackend`). The gated loopback bridge is in `crates/mcp`
(`start_gated_bridge`). The empty Assistant pane offers a Connect button for each agent
found on this computer, or the install commands when there is none. Settings lists found agents plus custom commands; the pane
switcher picks among them and shows the agent's own sign-in methods when needed.
The pane also shows the models and modes a running agent reports (`models`, `modes` or
session `configOptions`) and keeps the model chosen for each agent.
When the agent asks before it runs something of its own, the pane shows its question with
its options. Questions about PCBCraft's own tools are allowed at once, because the
review card already asks about the change. Commands that only read never ask.
Add file, a drop on the pane or a pasted picture sends pictures, text files and PDFs with a message, up to
eight at a time; `crates/assistant/src/attach.rs` holds the limits.
Own window moves the conversation out of the side panel; it opens again at its last place.
Replies are drawn from their Markdown; a code block has a Copy button.
Enter sends, Shift+Enter starts a new line and Escape stops the model. Messages sent
while it works wait above the box, where each can be edited, removed or sent at once
(Ctrl+Enter). The permission choice beside the box applies to the running agent.
An agent that needs a sign-in shows how, and gets the message once it is ready. When its
program ends, the pane shows its last error lines. A change left unanswered for four
minutes is declined, before the agent's own call runs out.
Custom commands and the active choice are kept in `assistant/agents.json` under
the user configuration folder.

### Packaging

Every desktop package ships `pcbcraft-cli` next to the `pcbcraft` binary (inside
`PCBCraft.app/Contents/MacOS` on macOS), and the package jobs fail if one does
not (`.github/scripts/check-helpers.sh`). The CLI is the only helper PCBCraft
provides; the agent itself is the user's own install. If the
CLI is missing, the ACP backend refuses with: `pcbcraft-cli was not found beside
the app`.

Flatpak and other sandboxes need filesystem access to the agent install and login
folders, plus network, same as other desktop agents that spawn Node-based adapters.
