"""Local stand-in for GitHub: API, uploads, downloads with redirects and ranges.
usage: python fake_github.py <port> <log> [cut]   ("cut": the first big upload is dropped halfway)"""
import base64, hashlib, http.server, itertools, json, os, re, sys, threading, urllib.parse
PORT, LOG, CUT = int(sys.argv[1]), open(sys.argv[2], "a", buffering=1), "cut" in sys.argv
ids, lock = itertools.count(1), threading.RLock()
repos = {n: dict(readme=None, releases=[]) for n in ("Someone/lantern-game", "Someone/second-game")}
repos["Someone/my-game"] = dict(readme=b"# My own page", releases=[])
repos["Someone/secret-game"] = dict(readme=b"x", private=True, releases=[])
repos["Someone/no-readme"] = dict(readme=None, code=True, releases=[])
# update of the kit itself: put a finished kit in "<log>.kit"
if os.path.exists(sys.argv[2] + ".kit"):
    kit = dict(id=next(ids), name="AutoUpdate-Launcher-for-Godot-9.0.0.exe", data=open(sys.argv[2] + ".kit", "rb").read(), state="uploaded")
    repos["Linkatplug/AutoUpdate-Launcher-for-Godot"] = dict(readme=b"x", releases=[dict(id=next(ids), tag="v9.0.0", name="9", body="", draft=False, latest=True, assets=[kit])])
WRITE, READ = "github_pat_good", "github_pat_readonly"
state = dict(cut=CUT, bytes=0)

class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def out(self, code, obj=None, headers={}, raw=None):
        o = raw if raw is not None else (b"" if obj is None else json.dumps(obj).encode())
        LOG.write(f"{self.command} {self.path} {self.headers.get('Range','')} -> {code} {len(o)}\n")
        self.send_response(code)
        for k, v in headers.items(): self.send_header(k, v)
        self.send_header("Content-Length", str(len(o))); self.end_headers(); self.wfile.write(o)
    def rel(self, r):
        return dict(id=r["id"], tag_name=r["tag"], draft=r["draft"], name=r["name"], body=r["body"],
                    assets=[dict(id=a["id"], name=a["name"], size=len(a["data"]), digest="sha256:" + hashlib.sha256(a["data"]).hexdigest(), state=a["state"]) for a in r["assets"]])
    def go(self):
        u = urllib.parse.urlsplit(self.path); q = dict(urllib.parse.parse_qsl(u.query)); path = urllib.parse.unquote(u.path)
        n = int(self.headers.get("Content-Length") or 0)
        if path.startswith("/envois/") and state["cut"] and n > 200000:
            state["cut"] = False
            m = re.match(r"/envois/repos/([^/]+/[^/]+)/releases/(\d+)/assets", path)
            self.rfile.read(n // 2)
            r = next(r for r in repos[m[1]]["releases"] if r["id"] == int(m[2]))
            r["assets"].append(dict(id=next(ids), name=q["name"], data=b"", state="starter"))
            LOG.write("CUT upload\n"); self.close_connection = True; self.connection.close(); return
        body = self.rfile.read(n) if n else b""
        with lock: self.route(path, q, body)
    do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = go
    def route(self, path, q, body):
        m = re.match(r"/stock/([^/]+/[^/]+)/(\d+)", path)
        if m:
            a = next(a for r in repos[m[1]]["releases"] for a in r["assets"] if a["id"] == int(m[2]))
            g = re.match(r"bytes=(\d+)-(\d+)", self.headers.get("Range") or "")
            state["bytes"] += len(a["data"]) if not g else int(g[2]) - int(g[1]) + 1
            if g: return self.out(206, raw=a["data"][int(g[1]):int(g[2]) + 1], headers={"Content-Range": f"bytes {g[1]}-{g[2]}/{len(a['data'])}"})
            return self.out(200, raw=a["data"])
        m = re.match(r"/web/([^/]+/[^/]+)/releases/(latest/download|download/([^/]+))/(.+)", path)
        if m:
            if not m[3] and os.path.exists(sys.argv[2] + ".stale"): m = re.match(r"(/web/([^/]+/[^/]+)/releases/)()(.+)", path.replace("latest/download/", "")); m = {1: m[2], 3: "n1", 4: m[4]}  # GitHub stays behind for minutes
            l = [r for r in repos[m[1]]["releases"] if not r["draft"] and (r["tag"] == m[3] if m[3] else r["latest"])]
            a = [a for r in l for a in r["assets"] if a["name"] == m[4] and a["state"] == "uploaded"]
            return self.out(302, headers={"Location": f"http://127.0.0.1:{PORT}/stock/{m[1]}/{a[0]['id']}"}) if a else self.out(404)
        m = re.match(r"/(api|envois)/repos/([^/]+/[^/]+)(/.*)?$", path)
        if not m: return self.out(404, {})
        tok = (self.headers.get("Authorization") or "").replace("Bearer ", "")
        if tok and tok not in (WRITE, READ): return self.out(401, dict(message="Bad credentials"))
        real = next((k for k in repos if k.lower() == m[2].lower()), None)
        if not real or (repos[real].get("private") and not tok): return self.out(404, dict(message="Not Found"))
        d, rest, c = repos[real], m[3] or "", self.command
        if c != "GET" and tok != WRITE: return self.out(403, dict(message="Resource not accessible by personal access token"))
        if rest == "": return self.out(200, dict(full_name=real, private=False))
        if rest == "/contents/": return self.out(200, []) if d["readme"] or d.get("code") else self.out(404, dict(message="This repository is empty."))
        if rest == "/contents/README.md":
            if c == "GET": return self.out(200, dict(content=base64.encodebytes(d["readme"]).decode(), sha=str(hash(d["readme"])))) if d["readme"] else self.out(404, dict(message="This repository is empty."))
            j = json.loads(body)
            if d["readme"] and j.get("sha") != str(hash(d["readme"])): return self.out(409, dict(message="sha"))
            d["readme"] = base64.b64decode(j["content"]); return self.out(201, {})
        if rest == "/releases":
            if c == "GET":
                l = [r for r in d["releases"] if tok == WRITE or not r["draft"]][::-1]; p = int(q.get("page", 1))
                return self.out(200, [self.rel(r) for r in l[(p - 1) * 100:p * 100]])
            if not d["readme"] and not d.get("code"): return self.out(422, dict(message="Repository is empty."))
            j = json.loads(body); r = dict(id=next(ids), tag=j["tag_name"], name=j.get("name"), body=j.get("body"), draft=j["draft"], latest=False, assets=[])
            d["releases"].append(r); return self.out(201, self.rel(r))
        if rest == "/releases/latest":
            r = next((r for r in d["releases"] if r["latest"] and not r["draft"]), None)
            return self.out(200, self.rel(r)) if r else self.out(404, dict(message="Not Found"))
        g = re.match(r"/releases/assets/(\d+)$", rest)
        if g and c == "PATCH":
            next(a for r in d["releases"] for a in r["assets"] if a["id"] == int(g[1]))["name"] = json.loads(body)["name"]; return self.out(200, {})
        if g:
            for r in d["releases"]: r["assets"] = [a for a in r["assets"] if a["id"] != int(g[1])]
            return self.out(204)
        g = re.match(r"/releases/(\d+)(/assets)?$", rest)
        r = next((r for r in d["releases"] if g and r["id"] == int(g[1])), None)
        if not r: return self.out(404, dict(message="Not Found"))
        if g[2]:
            if any(a["name"] == q["name"] for a in r["assets"]): return self.out(422, dict(message="already_exists"))
            r["assets"].append(dict(id=next(ids), name=re.sub(r"[^\w.\-]", ".", q["name"]), data=body, state="uploaded")); return self.out(201, dict(id=r["assets"][-1]["id"]))
        if c == "DELETE": d["releases"].remove(r); return self.out(204)
        if c == "PATCH":
            j = json.loads(body); r["draft"] = j["draft"]
            if j["make_latest"] == "true":
                for x in d["releases"]: x["latest"] = x is r
        return self.out(200, self.rel(r))
http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
