# Dot chat in Codex Desktop

Desktop sends a message to a Dot's messaging room. The send response acknowledges
the outgoing message. Dot's reply appears later in the room timeline. A Dot
profile ID, a Codex root thread ID and a messaging room ID identify different
objects.

These findings come from the Windows Store package `OpenAI.Codex`
`26.1117.4957.0`. Its Electron app reports version `26.1117.41037` in
`app/resources/app.asar`. The evidence is static. This investigation used no
account credentials and made no calls to the Dot service.

## Routes used by Desktop

The native HTTP transport resolves these paths against
`https://chatgpt.com/backend-api` in its production configuration.

| Operation | Method and path | How Desktop uses it |
| --- | --- | --- |
| Find a Dot | `GET /tbo` | Returns profiles in `items`. Desktop requests 25 at a time, follows `cursor`, and checks `is_primary`. |
| Look up a profile | `GET /tbo/{tbo_id}` or `GET /tbo/by-thread/{thread_id}` | Resolves the profile by Dot ID or from a known root thread. Personal profiles carry `messaging_room_id`. |
| Establish a room | `POST /tbo/{tbo_id}/messaging-room` or `POST /messaging/dots/{dot_id}/dm` | Desktop uses the first for an eligible personal Dot missing its room. It checks the returned profile ID and `messaging_room_id`. For a shared Dot it uses the second and takes the returned DM's `id`. |
| Read history | `GET /messaging/rooms/{room_id}/messages` | Returns `items`. Desktop defaults to 20 and can request `before`, `after`, `around`, or a particular `reply_root_message_id`. |
| Send a message | `POST /messaging/rooms/{room_id}/messages` | Sends `content.text`, with optional attachments or `reply_to.message_id`. The same client-generated value supplies `request_id` and `idempotency_token`. The returned `id` identifies the accepted outgoing message. |
| Receive replies | `GET /celsius/ws/user` | Returns a `websocket_url`. Desktop subscribes to `calpico-chatgpt-messaging`, handles `calpico-message-add` and `calpico-message-update` for the relevant room, and can recover missing content from history. |
| Watch activity | `POST /messaging/rooms/{room_id}/live` | The server-sent event `calpico-room-live-ready` establishes a subscription. Related WebSocket events report turn status. Message history supplies the conversation text. |

## Authentication and the proposed OAuth client

Desktop starts its managed ChatGPT browser login through the local app-server
RPC `account/login/start` with type `chatgpt`. It gets a `loginId` and
`authUrl`. The app-server handles the loopback callback and signals completion.
The bundled executable contains the default OAuth client ID from the upstream
Codex source. That source defaults to `https://auth.openai.com` as the
issuer, uses authorization code with S256 PKCE, and
allows the configured client ID to differ from the default. Static inspection
identifies the default, but cannot establish which registration a particular
session used. [Codex client ID selection](https://github.com/openai/codex/blob/cb1eea3e98ebc433ab5f9c12ce043e979d1902df/codex-rs/login/src/auth/manager.rs#L1717)
and [app-server login](https://learn.chatgpt.com/docs/app-server#3-log-in-with-chatgpt-browser-flow).

For backend requests, Desktop obtains managed authorization tied to the current
account and workspace. Its native transport checks the destination and expected
identity. The message sender also runs a client-integrity step. The bundle
contains both attestation and browser integrity paths. Reading the sender
establishes what Desktop does. Whether the service would accept a message
from an independent CLI using the same OAuth registration remains unverified.

OpenAI's documented OAuth flow lets a local open-source app dynamically
register its own client and request eligible Responses API usage. OpenAI
explicitly excludes access to existing ChatGPT conversations from that grant.
I found no documented Dot messaging grant or external app-server RPC for
sending a Dot DM. [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source)
and [registration and sign-in](https://developers.openai.com/siwc/token-sharing-open-source/sign-in).

Cloud Terrastodon has two relevant paths in revision `fd989bd`. Its Azure CLI
mode invokes `az account get-access-token`. Its own browser PKCE mode resolves
a client ID from configuration. A comparable integration here would need
either a Desktop operation that sends a room message on the caller's behalf
or a grant issued to the CLI that authorizes Dot messaging.
[Azure CLI token acquisition](https://github.com/AAFC-Cloud/Cloud-Terrastodon/blob/fd989bd357cbfc5d60ad06aff2a7677a3a46491f/crates/credentials/src/azure_access_token.rs#L43)
and [browser client selection](https://github.com/AAFC-Cloud/Cloud-Terrastodon/blob/fd989bd357cbfc5d60ad06aff2a7677a3a46491f/crates/credentials/src/pim_client_id.rs#L16).

## Implications for teamy-codex

1. A Windows `dot open` command can launch `codex://dots`. The registered
   handler opens the Dots home screen. This URL accepts neither a prompt nor a
   thread ID.
2. For direct chat, establish how the CLI can access an authorized Dot room
   before implementing login. The first read-only milestone is resolving the
   selected profile and reading one page of its existing room history. Reading
   should not implicitly provision a room.
3. Once a send-capable authorization path exists, design `dot send` to return
   the room and accepted message ID. Preserve the request ID across retries
   after an ambiguous network failure. Implement `dot watch` against history
   first, then add WebSocket updates and reconcile by message ID on reconnect.
   A future `send --wait` needs evidence that it can associate a later reply
   with this send when other messages arrive in the same room.

The existing `dot-jobs` feature owns a separate queue with its own caller and
connector credentials. Its loopback tests do not exercise Desktop messaging.
The existing `app-server thread start` command starts a Codex thread.
[Dot jobs](dot-jobs.md) and [app-server thread start](../src/cli/app_server/thread/start/app_server_thread_start_cli.rs).

## Where to check a later build

In the ASAR, the renderer files are under `webview/assets/async/` and the
main-process files are under `.vite/build/`. Chunk names change between
builds. The strings in the last column locate the call sites.

| File in this build | What to search for |
| --- | --- |
| `911644.eaf037cac0.js` | `include_room_preview`, `orbit-shared-dot-dm`, `calpico-chatgpt-messaging` |
| `136061.5ab0ca5a42.js` | `reply_root_message_id`, `idempotency_token`, `Failed to present an accepted dot message` |
| `191239.5fef3c52e8.js` | `createNativeMessagingApi`, `Messaging account changed` |
| `278283.682184ff0b.js` | `calpico-room-live-ready`, `/messaging/rooms/{room_id}/live` |
| `app-server-host.js` | `loginWithChatGpt`, `getBackendRequestAuth` |
| `early-bootstrap-916-2fd4cc5178eaa3b5.js` and `early-bootstrap-7-a5d632ed685e6979.js` | `createHttpFetchService`, `prodApiBaseUrl`, `https://chatgpt.com/backend-api`, `dotsHome` |
