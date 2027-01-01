# Pairing a phone or tablet

Keep the workstation awake with Armory Tracker open. Open **Mobile & sync**. On a trusted network where the tablet can reach the workstation, choose **Start session**. The desktop can use Ethernet even when the tablet uses Wi-Fi. No internet service or additional proxy is required for direct connections.

## Wired PCs and guest tablets

The QR supplies a destination and short-lived credentials. A tablet needs a permitted route to that destination before it can load the companion and ask to pair. A guest network can allow internet access while blocking access to every wired PC. Installing a reverse proxy on the same PC leaves it behind the same boundary.

If the networks are isolated, use an existing organization-approved private connection or an organization-hosted HTTPS endpoint accessible from both networks. The endpoint may be internal. For a relay, both devices connect outbound. The tablet uses HTTPS and the desktop uses a WebSocket over TLS. If neither a permitted route nor a shared endpoint exists, live pairing is unavailable. Keep guest isolation in place and never publish the desktop LAN hub.

**Connection settings** offers the following options.

| Connection | When to use it | What must be reachable |
| --- | --- | --- |
| Automatic (default) | Everyday use | The deployment's HTTPS relay if provisioned, otherwise the desktop's preferred IPv4 address. |
| Direct address | Trusted network or protected VPN | The selected desktop IPv4 address and TCP port. The page, PIN, signaling and fallback use plain HTTP. Avoid untrusted networks. |
| Tailscale HTTPS | Optional, for sites already using Tailscale | Both devices on the same permitted tailnet, private HTTPS available, and no existing Serve or Funnel configuration on this PC. |
| Self-hosted Armory relay | Separate networks with a common HTTPS endpoint | An organization-owned host running the relay behind a WebSocket-capable HTTPS proxy. |
| Organization’s HTTPS proxy | An existing proxy can reach the desktop | The proxy forwards only the session path to the workstation over a protected link. |

## Pair

1. Leave **Connection settings** on **Automatic**. For a manual relay or custom proxy, enter just the HTTPS origin, such as `https://inventory.example.org`. The domain must belong to your deployment. A QR containing localhost points at the scanning device itself.
2. Check **Session settings**. If PIN verification is enabled, the user who starts the session needs a Quick PIN. Set one in **Settings** under the user record if needed.
3. Choose **Start session**. For remote connections the desktop fetches the mobile page and checks its entry script through the configured URL. Both the desktop and the phone must be able to reach that hostname. A successful desktop check cannot verify LTE coverage, phone DNS or device policy.
4. Scan the one-time QR within two minutes. Compare the six digits on both devices and approve only a match. Enter the session owner's Quick PIN on the phone when requested. The comparison code and Quick PIN have different purposes.
5. Check **Sync** on the tablet for the cached asset count and pending changes. The cache can cover short interruptions after initial pairing. Keep the tab open and use the same browser, protocol, hostname and port when reconnecting. Finish syncing before ending the session. Connectivity checks do not extend the server's idle timeout.

## Camera and barcode scanning

Live video needs a browser-trusted HTTPS page and camera permission. A VPN can encrypt traffic while the browser still sees an HTTP address. When live video is unavailable, **Take barcode photo** opens the system capture or file picker on supported devices. Only the decoded text goes to lookup or audit. The app does not upload or store the barcode photo. Asset evidence photos use a separate control.

On a Windows PC with Tailscale already installed, select **Connection settings → Tailscale HTTPS**. The desktop uses a temporary mobile-only loopback listener and runs private Serve for the session. Closing the session stops that route. It does not activate Funnel, edit firewall settings, change the tailnet's HTTPS policy or overwrite other Serve routes. Certificate issuance can publish the machine's DNS name in certificate transparency logs. See [Tailscale HTTPS](https://tailscale.com/docs/how-to/set-up-https-certificates) and [Serve](https://tailscale.com/docs/features/tailscale-serve).

To move from HTTP to HTTPS, sync pending changes before ending the original session. Scan a fresh QR. Browser storage for the HTTP address is separate.

## Automatic WebRTC connection

After approval and PIN unlock, the tablet requests an inventory snapshot and starts WebRTC negotiation in the background. It exchanges the offer, answer and ICE candidates through the paired session. Windows WebView2 and the tablet browser check possible direct paths. This uses a data channel with no camera or microphone permission.

**WebRTC · Direct** means the data channel is open. Lookups, inventory sync and photos then travel over it. If the peer connection drops, the app tries the original address again and renegotiates automatically. Reads can retry immediately. Changes awaiting acknowledgment stay in the queue and keep their operation IDs. If both routes are down, keep the tab open until the session can reconnect.

WebRTC does not supply the initial page or signaling route. The initial HTTP page on a direct address can be modified by someone on an untrusted network, even if the subsequent channel is encrypted. Use an organization-controlled HTTPS endpoint or protected VPN for sensitive data. Never use the plain HTTP flow on guest Wi-Fi.

### Deployment options for administrators

- By default ICE uses host candidates only. No public STUN, TURN or hosted signaling service is configured. Browser privacy controls and network policies can limit candidate availability. A site with its own STUN server can set `VITE_ARMORY_STUN_URL=stun:stun.example.org:3478` **at frontend build time** to also discover NAT mappings. This value is public in both bundles. Never put credentials in it. STUN cannot guarantee a direct connection. The existing HTTPS route provides fallback when ICE fails.
- For a site with separate networks, supply `ARMORY_RELAY_URL` (HTTPS origin) and `ARMORY_RELAY_SECRET` to the Windows desktop process through the site's deployment tooling. Restart the app. **Automatic** uses this address and never attaches the deployment secret to a manually entered URL. A broken provisioned endpoint gives a connection error. The app never silently downgrades such a deployment to direct HTTP. Keep the secret out of build variables, source control and logs.
- The relay URL must be reachable by the desktop and tablet. Keep the workstation running for the entire session. No Windows firewall or router settings are changed automatically.

## Stable relay deployment

An administrator sets this up once. Staff leave **Connection settings** on **Automatic**. The workstation needs outbound HTTPS and secure WebSockets. The tablet needs HTTPS to the same host and permission to use the camera. The desktop requires no inbound firewall exception in relay mode.

1. Choose a dedicated hostname such as `inventory.example.org` that both networks can reach on TCP 443. Use a publicly trusted certificate compatible with the desktop's bundled trust roots and the tablet. A private host can use an existing trusted certificate and a site-managed proxy.
2. On the approved server, use the matching `armory-relay.exe` from the Windows build. Set `ARMORY_RELAY_SECRET` through the service environment to a unique, random secret for this deployment, for example 32 random bytes encoded as hex. Run the relay as an unprivileged service. It requires a secret and listens on `127.0.0.1:8790` by default. Check `http://127.0.0.1:8790/health` locally. Keep the relay port private.
3. For an example using [Caddy automatic HTTPS](https://caddyserver.com/docs/automatic-https), set `ARMORY_RELAY_HOST` in Caddy's environment to the hostname alone. Use the [Caddyfile](../deploy/Caddyfile) on that same server. The default public certificate flow requires the appropriate public DNS and inbound certificate validation routes on the **server**. With DNS in place, validate with `caddy validate --config deploy/Caddyfile --adapter caddyfile` and run Caddy with that configuration. Confirm that an external request to `/health` returns 404. Use an existing site proxy instead if the server cannot meet those requirements.
4. Provision `ARMORY_RELAY_URL=https://inventory.example.org` using the actual hostname and the matching `ARMORY_RELAY_SECRET` in each authorized desktop process's environment. Protect access to those accounts. Leave both values off the tablet. Restart Armory Tracker, start an Automatic session and verify QR pairing, camera permission and a test scan from the tablet's actual network.

The relay registration secret authenticates desktops. The QR and approval step authorize mobile devices. Rotate the secret if a workstation is compromised and upgrade desktop and relay together. Never reuse this relay origin for unrelated or untrusted applications.

### Proxy requirements

- Route `/tunnel/register` to the relay, preserving the WebSocket upgrade, query string and Authorization header.
- Route `/s/*` to the same relay instance. Preserve the full path, query, method, Authorization header and body. Support GET, HEAD and POST. Disable response caching and redact session URLs, query strings and credentials from logs.
- The desktop connects outbound to the relay. Do not expose the desktop peer sync, login, RPC or database services to the internet. The relay and TLS endpoint serve the mobile client and handle pairing metadata. Use infrastructure you trust.
- For a custom proxy that connects directly to the desktop, forward only `/s/*` to the configured HTTP listener. The port shown in the app is authoritative, even if its number resembles an HTTPS port. Use a protected upstream network.

## Troubleshooting

- **Paired but no WebRTC indicator** — Continue using the existing session if the tablet shows it is connected. Some networks block direct traffic. The app retries automatically. If both routes fail, check the original address first.

- **Waiting for the pairing link to open** — If this persists after opening the link, the desktop has not seen a request with the current QR token. Check the address, network isolation and whether Windows permits the listener on the intended private network. Keep firewall protection enabled. This status alone cannot identify the cause.
- **Windows Firewall blocks this app** — The desktop detected an explicit inbound TCP block for its executable on that adapter's profile. Select a permitted adapter shared with the tablet or use an approved HTTPS endpoint. The read-only check may be unavailable under local policy. Loading the page on the PC alone cannot prove remote access.
- **Pairing link reached this PC** — A request for the current link arrived. A browser preview can also trigger this. Open the page in the tablet's browser and wait for the matching codes. Loading the page grants no access and does not consume the code.
- **Tunnel fails** — Check the relay process, TLS certificate, WebSocket upgrade and shared secret. The development-only Quick Tunnel option is disabled in release builds.
- **Mobile page opens but stalls** — Check the proxy path for scripts and the pairing API. Use the phone's regular browser. A previously used or expired QR needs a new code. With single-device pairing, revoke the old device before replacing it.
- **Camera unavailable** — Check HTTPS and camera permission. Try **Take barcode photo**, manual entry or an external scanner. Never send a screenshot of a live QR or its private link to support.
- **Unknown Quick PIN** — The tablet needs the session owner's Quick PIN. An administrator can reset it in **Settings → Staff & Roles → Edit** while the tablet is waiting. The six matching digits only identify the pairing request.
