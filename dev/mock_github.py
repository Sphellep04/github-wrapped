#!/usr/bin/env python3
"""A tiny stand-in for GitHub, so the fetch code and the sign-in flow can be
tested with no real account or network.

  python3 dev/mock_github.py            # listens on 127.0.0.1:9100

Point the tool at it:
  GITHUB_GRAPHQL_URL=http://127.0.0.1:9100/graphql
  GITHUB_OAUTH_URL=http://127.0.0.1:9100
  GITHUB_CLIENT_ID=mock-id  GITHUB_CLIENT_SECRET=shh

Signing in as any user works: the OAuth code is the login name, so
/login/oauth/authorize always "approves" and the person is whoever
the `login_as` query value says (default: octo).
"""
import json, random, sys, urllib.parse
from datetime import date, datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LOG = []
REPOS = [("mock/big-repo", False, "Rust", "#dea584", 230), ("mock/site", False, "TypeScript", "#3178c6", 90),
         ("mock/notes", True, "Python", "#3572A5", 40), ("mock/tiny", False, "Go", "#00ADD8", 6)]

def calendar(year, seed, scale):
    rnd = random.Random(seed)
    d0, d1 = date(year, 1, 1), date(year, 12, 31)
    start = d0 - timedelta(days=(d0.weekday() + 1) % 7)  # Sunday
    weeks, cur, d = [], [], start
    while d <= d1 + timedelta(days=6):
        n = 0 if rnd.random() < 0.45 else int(rnd.expovariate(1 / scale))
        cur.append({"date": d.isoformat(), "contributionCount": n})
        if len(cur) == 7:
            weeks.append({"contributionDays": cur}); cur = []
        d += timedelta(days=1)
        if d > d1 + timedelta(days=6) and not cur: break
    return weeks

def summary(login, year):
    scale = 3.2 if year % 2 == 0 else 2.2
    return {"user": {"id": "U_" + login, "login": login, "name": login.title(), "avatarUrl": "http://127.0.0.1/a.png",
        "contributionsCollection": {"totalCommitContributions": sum(r[4] for r in REPOS), "totalIssueContributions": 7,
            "totalPullRequestContributions": 31, "totalPullRequestReviewContributions": 12, "totalRepositoryContributions": 3,
            "restrictedContributionsCount": 14,
            "contributionCalendar": {"weeks": calendar(year, hash((login, year)) & 0xffff, scale)},
            "commitContributionsByRepository": [{"repository": {"nameWithOwner": n, "isPrivate": p,
                "primaryLanguage": {"name": l, "color": c}}, "contributions": {"totalCount": k}} for n, p, l, c, k in REPOS]}}}

def history(variables):
    full = f'{variables["owner"]}/{variables["name"]}'
    total = next((r[4] for r in REPOS if r[0] == full), 0)
    after = int(variables["after"]) if variables.get("after") else 0
    since = datetime.fromisoformat(variables["from"].replace("Z", "+00:00"))
    nodes = []
    for i in range(after, min(total, after + 100)):
        t = since + timedelta(hours=(i * 37) % 8000, minutes=i % 60)
        nodes.append({"committedDate": t.strftime("%Y-%m-%dT%H:%M:%SZ"), "messageHeadline": f"Mock commit {i} in {full}",
                      "additions": (i * 13) % 300, "deletions": (i * 7) % 120})
    more = after + 100 < total
    return {"repository": {"defaultBranchRef": {"target": {"history": {
        "pageInfo": {"hasNextPage": more, "endCursor": str(after + 100) if more else None}, "nodes": nodes}}}}}

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, code, body, ctype="application/json", extra=None):
        b = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(b)))
        for k, v in (extra or {}).items(): self.send_header(k, v)
        self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        u = urllib.parse.urlparse(self.path); q = urllib.parse.parse_qs(u.query)
        if u.path == "/login/oauth/authorize":
            who = q.get("login_as", ["octo"])[0]
            back = q["redirect_uri"][0] + "?" + urllib.parse.urlencode({"code": who, "state": q["state"][0]})
            LOG.append(("authorize", q.get("scope", [""])[0]))
            return self.send(302, b"", extra={"Location": back})
        if u.path == "/__log": return self.send(200, LOG)
        self.send(404, {"message": "not found"})
    def do_POST(self):
        n = int(self.headers.get("Content-Length", 0)); body = json.loads(self.rfile.read(n) or b"{}")
        if self.path == "/login/oauth/access_token":
            if body.get("client_secret") != "shh": return self.send(200, {"error": "incorrect_client_credentials"})
            if not body.get("code"): return self.send(200, {"error": "bad_verification_code"})
            LOG.append(("token", body["code"]))
            return self.send(200, {"access_token": "mock-token-" + body["code"], "token_type": "bearer"})
        if self.path == "/graphql":
            auth = self.headers.get("Authorization", "")
            if not auth.startswith("Bearer mock-token-"): return self.send(401, {"message": "Bad credentials"})
            me = auth.split("mock-token-")[1]; q, v = body["query"], body.get("variables", {})
            if "viewer" in q: return self.send(200, {"data": {"viewer": {"login": me}}})
            if "contributionsCollection" in q:
                LOG.append(("summary", v["login"], v["from"][:4])); return self.send(200, {"data": summary(v["login"], int(v["from"][:4]))})
            if "history(" in q:
                LOG.append(("history", v["owner"] + "/" + v["name"], v.get("after"))); return self.send(200, {"data": history(v)})
        self.send(404, {"message": "unknown"})

if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 9100
    print(f"mock GitHub on http://127.0.0.1:{port}"); ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
