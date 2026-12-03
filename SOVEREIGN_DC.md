# Machine Fabric ? Sovereign Desktop Commander RAP bridge

RigInfinity owns agent orchestration; V3 Machine Fabric owns Windows
machine policy, operation IDs, receipts and browser fencing. V5 supplies
the stdio bridge in `01_Forkable/FKB00_Runtime/00_A0_Core/aspace-sovereign-dc`.
The native RigInfinity daemon can explicitly opt in using
`ASPACE_DC_MCP_COMMAND_JSON` (JSON argv, no shell string). The proxy does
not launch AMF, retry effects, or fall back to the hosted provider.
It performs a bounded tool inventory and health handshake before it
publishes `sovereign-dc-rap.json` in the daemon state directory. Its RAP
toolset is loopback-only. When the daemon exits, its proxy and child
transport are dropped; the independently running AMF remains alive.

WSL example (configure the path to the actual V5 checkout):
```sh
export ASPACE_DC_MCP_COMMAND_JSON='["/mnt/c/Python314/python.exe","C:/Users/amado/.aspace/sources/V5-dc-recovery/01_Forkable/FKB00_Runtime/00_A0_Core/aspace-sovereign-dc/sovereign_dc_bridge.py"]'
cargo build -p infinity-daemon
python3 crates/infinity-daemon/tests/live_sovereign_dc.py --daemon target/debug/riginfinity-daemon
```

No public endpoint is opened. A remote transport must remain separately
authenticated (e.g. an already trusted private SSH connection).
RAP publication does not itself prove that a particular agent session
has consumed the toolset; the live test exercises daemon RAP dispatch
and callbacks using a separate local client. Normal Chrome activation
and external remote access are separate acceptance gates.
