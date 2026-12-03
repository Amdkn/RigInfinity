#!/usr/bin/env python3
"""Live RAP proof. Run from Linux/WSL with ASPACE_DC_MCP_COMMAND_JSON set.
No user processes are stopped: only the isolated daemon created here."""
import argparse
import http.server
import json
import os
import pathlib
import queue
import signal
import subprocess
import tempfile
import threading
import time
import urllib.request
import uuid

def request(url, data=None):
    body = None if data is None else json.dumps(data).encode()
    req = urllib.request.Request(url, data=body,
        headers={"Content-Type": "application/json"} if body else {})
    with urllib.request.urlopen(req, timeout=15) as resp:
        return resp.read()

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--daemon", required=True)
    p.add_argument("--receipt")
    args = p.parse_args()
    if not os.environ.get("ASPACE_DC_MCP_COMMAND_JSON"):
        raise SystemExit("explicit AMF command required")
    q = queue.Queue()
    class Callback(http.server.BaseHTTPRequestHandler):
        def do_POST(self):
            q.put(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
            self.send_response(200)
            self.end_headers()
        def log_message(self, *_): pass
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Callback) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        cb = f"http://127.0.0.1:{server.server_port}/callback"
        with tempfile.TemporaryDirectory(prefix="rig-dc-live-") as td:
            state = pathlib.Path(td)
            discovery = state / "sovereign-dc-rap.json"
            env = dict(os.environ, INFINITY_STATE_DIR=td, INFINITY_WS_BIND="127.0.0.1",
                       NO_PROXY="127.0.0.1,localhost", no_proxy="127.0.0.1,localhost")
            with (state / "daemon.log").open("w+") as log:
                proc = subprocess.Popen([args.daemon], env=env, stdout=log, stderr=log)
                try:
                    until = time.monotonic() + 80
                    while not discovery.exists():
                        if proc.poll() is not None or time.monotonic() > until:
                            log.seek(0)
                            raise RuntimeError(log.read()[-2500:])
                        time.sleep(.2)
                    cfg = json.loads(discovery.read_text())
                    manifest = json.loads(request(cfg["manifest_url"]))
                    assert manifest["name"] == "aspace_sovereign_dc-mcp", manifest
                    def invoke(tool, arguments):
                        call_id = uuid.uuid4().hex
                        body = dict(operation="aspace_sovereign_dc_invoke_tool",
                            arguments=dict(tool_name=tool, arguments=arguments),
                            id=call_id, call_id=call_id, group_id="dc-live-proof",
                            callback_url=cb)
                        assert request(cfg["endpoint"], body) == b"OK"
                        result = q.get(timeout=45)
                        assert result["type"] == "tool_result", result
                        assert result["id"] == call_id, result
                        return json.loads(result["text"])
                    health = invoke("amf_health", {})
                    assert health["aggregate"] == "ONLINE", health
                    print("NATIVE_RIG_DAEMON_RAP_MCP_AMF_HEALTH_PASS", flush=True)
                    if args.receipt:
                        receipt = invoke("amf_get_receipt", {"operation_id":args.receipt})
                        assert receipt["state"] == "SUCCEEDED", receipt
                        print("NATIVE_RIG_DURABLE_RECEIPT_PASS", flush=True)
                finally:
                    if proc.poll() is None:
                        proc.send_signal(signal.SIGTERM)
                        try: proc.wait(timeout=12)
                        except subprocess.TimeoutExpired:
                            proc.kill()
                            proc.wait()
                    if proc.returncode != 0:
                        log.seek(0)
                        print(log.read()[-2500:])
                    assert proc.returncode == 0, proc.returncode
                    assert not discovery.exists(), "stale RAP discovery file"
                    print("NATIVE_RIG_SHUTDOWN_CLEAN_PASS", flush=True)

if __name__ == "__main__":
    main()
