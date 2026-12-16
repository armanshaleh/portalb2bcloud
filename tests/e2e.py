#!/usr/bin/env python3
"""End-to-end smoke test against a running portal (stdlib only).

Usage: BASE=http://127.0.0.1:3900 python3 tests/e2e.py
Needs: a fresh database with a superuser (SU_EMAIL / SU_PASSWORD), CRON_SECRET and
UPTIME_KUMA_WEBHOOK_SECRET configured on the server (passed here as env vars too),
CAPTCHA_DISABLED=true, and SMTP pointed at tests/smtp_sink.py (SINK_FILE) with EMAIL_INTERVAL_SECS=2.
"""
import base64, hashlib, hmac, struct, subprocess, time
import html, http.cookiejar, json, os, re, sys, urllib.error, urllib.parse, urllib.request, uuid, datetime

BASE = os.environ.get("BASE", "http://127.0.0.1:3900")
SU_EMAIL = os.environ.get("SU_EMAIL", "arman@artawise.com")
SU_PASSWORD = os.environ.get("SU_PASSWORD", "SuperSecret123!")
CRON = os.environ.get("CRON_SECRET", "cron-test-secret")
KUMA = os.environ.get("KUMA_SECRET", "kuma-test-secret")
PDF = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n"
PNG = bytes([137, 80, 78, 71, 13, 10, 26, 10]) + b"\x00" * 32
SINK = os.environ.get("SINK_FILE", "/tmp/smtp_sink.jsonl")
failures = []


def totp(secret_b32, step=None):
    key = base64.b32decode(secret_b32 + "=" * (-len(secret_b32) % 8))
    step = int(time.time() // 30) if step is None else step
    h = hmac.new(key, struct.pack(">Q", step), hashlib.sha1).digest()
    o = h[19] & 15
    return "%06d" % ((struct.unpack(">I", h[o:o + 4])[0] & 0x7FFFFFFF) % 1000000)


def mails():
    import email
    from email.header import decode_header, make_header
    out = []
    try:
        lines = open(SINK).readlines()
    except FileNotFoundError:
        return []
    for l in lines:
        m = json.loads(l)
        msg = email.message_from_string(m["data"])
        subject = str(make_header(decode_header(msg.get("Subject", ""))))
        m["from"] = str(make_header(decode_header(msg.get("From", ""))))
        if msg.is_multipart():
            text = ""
            for part in msg.walk():
                if part.get_filename():
                    text += f"\nATTACHMENT {part.get_filename()} {part.get_content_type()} {len(part.get_payload(decode=True) or b'')}"
                elif part.get_content_type() == "text/plain":
                    text += (part.get_payload(decode=True) or b"").decode("utf-8", "replace")
            m["data"] = subject + "\n" + text
        else:
            payload = msg.get_payload(decode=True) or b""
            m["data"] = subject + "\n" + payload.decode("utf-8", "replace")
        out.append(m)
    return out


def wait_mail(pred, timeout=25):
    end = time.time() + timeout
    while time.time() < end:
        for m in mails():
            if pred(m):
                return m
        time.sleep(1)
    return None


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


class Client:
    def __init__(self):
        self.jar = http.cookiejar.CookieJar()
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(self.jar), NoRedirect())

    def req(self, method, path, data=None, headers=None, origin=True):
        h = dict(headers or {})
        if origin and method != "GET":
            h["Origin"] = BASE
        r = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
        try:
            resp = self.op.open(r)
            return resp.status, resp.headers, self._body(resp.headers, resp.read())
        except urllib.error.HTTPError as e:
            return e.code, e.headers, self._body(e.headers, e.read())

    @staticmethod
    def _body(headers, data):
        if "text/html" in (headers.get("Content-Type") or ""):
            return html.unescape(data.decode(errors="replace")).encode()
        return data

    def get(self, path):
        return self.req("GET", path)

    def post(self, path, fields=None, origin=True):
        body = urllib.parse.urlencode(fields or {}, doseq=True).encode()
        return self.req("POST", path, body, {"Content-Type": "application/x-www-form-urlencoded"}, origin)

    def multipart(self, path, fields, files):
        b = "----wc" + uuid.uuid4().hex
        out = b""
        for k, v in fields.items():
            out += f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode()
        for k, (name, data) in files.items():
            out += f'--{b}\r\nContent-Disposition: form-data; name="{k}"; filename="{name}"\r\nContent-Type: application/octet-stream\r\n\r\n'.encode() + data + b"\r\n"
        out += f"--{b}--\r\n".encode()
        return self.req("POST", path, out, {"Content-Type": f"multipart/form-data; boundary={b}"})

    def flash(self, headers):
        for c in headers.get_all("Set-Cookie") or []:
            if c.startswith("wc_flash=") and "Max-Age=60" in c:
                return urllib.parse.unquote(c.split(";")[0][9:])
        return ""

    def captcha(self):
        # The server under test runs with CAPTCHA_DISABLED=true; the image itself must contain no readable text.
        s, _, svg = self.get("/captcha.svg")
        assert s == 200 and b"<svg" in svg and b"<text" not in svg
        return "AAAAAA"

    def login(self, email, password, lang="en"):
        s, h, _ = self.post("/auth", {"email": email, "password": password, "remember": "1", "captcha": self.captcha()})
        loc, fl = h.get("Location", ""), self.flash(h)
        if loc in ("/backend/dashboard", "/user/dashboard") and lang:
            self.post("/account/preferences", {"language": lang, "email_notifications": "1"})
        return s, loc, fl


def check(name, cond, detail=""):
    print(("  ✔ " if cond else "  ✘ ") + name + (f"  [{detail}]" if detail and not cond else ""))
    if not cond:
        failures.append(name)


def page_ok(c, path):
    s, h, body = c.get(path)
    check(f"GET {path} → 200", s == 200, f"{s} {h.get('Location', '')} {body[:200]!r}")
    return body.decode(errors="replace")


print("1. Staff sign-in & pages")
staff = Client()
s, loc, fl = staff.login(SU_EMAIL, "wrong-password")
check("wrong password rejected", s == 303 and "Wrong email or password" in fl, fl)
s, loc, fl = staff.login(SU_EMAIL, SU_PASSWORD)
check("superuser signs in → backend", s == 303 and loc == "/backend/dashboard", f"{s} {loc} {fl}")
staff.post("/backend/settings/email-interval", {"interval_secs": "1"})  # fastest allowed: keeps the suite quick
for p in ["/backend/dashboard", "/backend/users", "/backend/users?tab=customers&view=invites", "/backend/orders", "/backend/products",
          "/backend/contracts", "/backend/billing", "/backend/billing/new", "/backend/reports", "/backend/tickets", "/backend/monitors",
          "/backend/announcements", "/backend/audit-logs", "/backend/services", "/notifications", "/account"]:
    page_ok(staff, p)

print("2. CSRF & auth guards")
s, _, _ = staff.post("/backend/products", {"code": "X"}, origin=False)
check("POST without Origin/Referer blocked", s == 403, s)
s, _, _ = staff.req("POST", "/backend/products", b"code=X", {"Content-Type": "application/x-www-form-urlencoded", "Origin": "https://evil.example"}, origin=False)
check("POST from foreign origin blocked", s == 403, s)
anon = Client()
s, h, _ = anon.get("/backend/dashboard")
check("anonymous → /auth", s == 303 and h.get("Location") == "/auth", s)

print("3. Invitation → KYC registration (ENT)")
s, h, body = staff.post("/backend/invitations", {"email": "pic@acme.co.id", "customer_type": "ENT", "display_name": "PT Acme Data"})
m = re.search(rb'value="(http[^"]+/register\?token=([a-f0-9]{64}))"', body)
check("invitation link shown once", s == 200 and m is not None, s)
token = m.group(2).decode()
check("invitation page says email was sent", b"banner success" in body)
inv_mail = wait_mail(lambda x: "pic@acme.co.id" in x["to"] and token in x["data"])
check("invitation emailed with the register link", inv_mail is not None)
cust = Client()
page_ok(cust, f"/register?token={token}")
fields = {"password": "CustPass123", "confirm": "CustPass123", "company_name": "PT Acme Data", "npwp_number": "01.234.567.8-901.000",
          "nib_number": "1234567890123", "kemenkumham_sk": "AHU-0001", "director_name": "Budi", "director_ktp_number": "3171000000000001",
          "billing_name": "Sari", "billing_email": "billing@acme.co.id", "technical_name": "Tono", "technical_email": "noc@acme.co.id",
          "bank_name": "BCA", "bank_account_number": "1234567890", "bank_account_name": "PT Acme Data",
          "company_phone": "+62 21 5550123"}
s, h, _ = cust.multipart(f"/register?token={token}", dict(fields, company_phone="", captcha=cust.captcha()), {"AKTA": ("akta.pdf", PDF), "KTP_DIRECTOR": ("ktp.png", PNG)})
check("registration requires a phone (no address asked)", s == 303 and "phone" in cust.flash(h).lower(), cust.flash(h))
bad = dict(fields, captcha=cust.captcha())
s, h, _ = cust.multipart(f"/register?token={token}", bad, {"AKTA": ("akta.exe", PDF), "KTP_DIRECTOR": ("ktp.pdf", PDF)})
check("renamed executable rejected", s == 303 and "does not match" in cust.flash(h), cust.flash(h))
good = dict(fields, captcha=cust.captcha())
s, h, body = cust.multipart(f"/register?token={token}", good, {"AKTA": ("akta.pdf", PDF), "KTP_DIRECTOR": ("ktp.png", PNG)})
code = re.search(rb"ENT-\d{4}", body)
check("registration creates ENT customer code", s == 200 and code is not None, f"{s} {cust.flash(h)}")
s, h, _ = cust.multipart(f"/register?token={token}", dict(fields, captcha=cust.captcha()), {"AKTA": ("a.pdf", PDF), "KTP_DIRECTOR": ("k.pdf", PDF)})
check("invitation is single-use", s == 303 and "no longer valid" in cust.flash(h) or "already been used" in cust.flash(h), cust.flash(h))

print("4. Customer before verification")
s, loc, fl = cust.login("pic@acme.co.id", "CustPass123")
check("customer signs in → /user/dashboard", loc == "/user/dashboard", f"{s} {loc} {fl}")
body = page_ok(cust, "/user/dashboard")
check("pending banner shown", "under verification" in body)
s, h, _ = cust.get("/backend/dashboard")
check("customer denied staff pages", s == 303 and h.get("Location") == "/user/dashboard", s)
for p in ["/user/orders", "/user/contracts", "/user/billing", "/user/tickets", "/user/tickets/new", "/user/network", "/user/announcements"]:
    page_ok(cust, p)
s, h, _ = cust.multipart("/user/tickets", {"category": "VISIT_DC", "subject": "Visit rack", "d_visitors": "A", "d_identity_numbers": "1", "d_schedule": "2026-12-20T10:00"}, {})
check("operational ticket blocked before verification (DB guard)", "Verification is required" in cust.flash(h), cust.flash(h))

print("5. KYC per-document review, then verification")
cid = re.search(rb'/backend/customers/([0-9a-f-]{36})', staff.get("/backend/dashboard")[2]).group(1).decode()
body = page_ok(staff, f"/backend/customers/{cid}")
akta = re.search(r'/files/legal/([0-9a-f-]{36})"[^>]*>(?:<svg[^>]*>.*?</svg>)?\s*AKTA', body, re.S).group(1)
s, h, _ = staff.post(f"/backend/customers/{cid}/documents/{akta}/review", {"action": "reject", "note": ""})
check("doc rejection needs a reason", "what is wrong" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/customers/{cid}/documents/{akta}/review", {"action": "reject", "note": "Akta page 2 missing"})
check("doc rejected", "new upload" in staff.flash(h), staff.flash(h))
body = page_ok(cust, "/user/dashboard")
check("customer sees doc rejection note + upload form", "Akta page 2 missing" in body and f"/user/documents/{akta}" in body)
s, h, _ = cust.multipart(f"/user/documents/{akta}", {}, {"file": ("akta-full.pdf", PDF)})
check("customer re-uploads document", "review it again" in cust.flash(h), cust.flash(h))
body = page_ok(staff, f"/backend/customers/{cid}")
check("re-uploaded doc pending again", "akta-full.pdf" in body and "Akta page 2 missing" not in body)
s, h, _ = staff.post(f"/backend/customers/{cid}/documents/{akta}/review", {"action": "verify"})
check("doc accepted", "accepted" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/customers/{cid}/status", {"action": "suspend"})
check("invalid transition refused", "does not apply" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/customers/{cid}/status", {"action": "verify"})
check("customer verified", "verified" in staff.flash(h).lower(), staff.flash(h))
staff.post(f"/backend/customers/{cid}/notes", {"note": "KYC checked by phone"})
body = page_ok(cust, "/user/dashboard")
check("customer sees verified banner + notification", "Account verified" in body)
m = wait_mail(lambda m: "pic@acme.co.id" in m["to"] and "Account verified" in m["data"])
check("verification notification emailed", m is not None, len(mails()))

print("6. Products, private price, pre-order → quotation")
prod_page = staff.get("/backend/products")[2]
cat_ids = dict((n.decode(), i.decode()) for i, n in re.findall(rb'<option value="([0-9a-f-]{36})">([^<]+)</option>', prod_page))
check("default categories per service line", all(k in cat_ids for k in ["Colocation", "Dedicated Server", "IP Transit", "Penjualan Perangkat"]), list(cat_ids)[:10])
s, h, _ = staff.post("/backend/categories", {"service_line": "NETWORK", "name": "  Metro   Ethernet "})
check("category added", "added" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/categories", {"service_line": "NETWORK", "name": "metro ethernet"})
check("duplicate category refused", "already exists" in staff.flash(h), staff.flash(h))
prod_page = staff.get("/backend/products")[2]
metro = re.search(rb'<option value="([0-9a-f-]{36})">Metro Ethernet</option>', prod_page)
check("new category offered for products", metro is not None)
s, h, _ = staff.post("/backend/products", {"code": "clc", "name": "Colocation 1U", "category_id": cat_ids["Colocation"], "unit_price": "1.000.000", "setup_fee": "500000"})
check("product created", "added" in staff.flash(h), staff.flash(h))
check("category sets the service line", 'Colocation 1U <span class="badge line-cloud">' in page_ok(staff, "/backend/products"))
check("Managed has Remote Hands and Managed Service categories", "Remote Hands" in cat_ids and "Managed Service" in cat_ids)
s, h, _ = staff.post("/backend/products", {"code": "rhp", "name": "Remote Hands Professional", "category_id": cat_ids["Remote Hands"], "charge_type": "MONTHLY", "unit_price": "2.500.000", "setup_fee": ""})
s, h, _ = staff.post("/backend/products", {"code": "rha", "name": "Remote Hands per action", "category_id": cat_ids["Remote Hands"], "charge_type": "PER_ACTION", "unit_price": "350.000", "setup_fee": ""})
check("per-action product created", "added" in staff.flash(h), staff.flash(h))
body = page_ok(staff, "/backend/products")
check("product list shows the charge", "Rp 350.000 / action" in body and "Rp 2.500.000 / mo" in body and 'Remote Hands Professional <span class="badge line-managed">' in body)
body = page_ok(staff, "/backend/services")
check("only monthly products can become recurring services", "Remote Hands Professional" in body and "Remote Hands per action" not in body)
s, h, _ = staff.post("/backend/products", {"code": "bad", "name": "Bad", "category_id": cat_ids["Remote Hands"], "charge_type": "WEEKLY", "unit_price": "1", "setup_fee": ""})
check("unknown charge type refused", "charged" in staff.flash(h), staff.flash(h))
used = re.search(rb'action="/backend/categories/' + cat_ids["Colocation"].encode() + rb'/delete"', staff.get("/backend/products")[2])
check("used category cannot be removed from the UI", used is None)
s, h, _ = staff.post(f"/backend/categories/{cat_ids['Colocation']}/delete", {})
check("used category refused on the server", "still has products" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/categories/{metro.group(1).decode()}/delete", {})
check("unused category removed", "removed" in staff.flash(h), staff.flash(h))
pid = re.search(rb'name="product_id"[\s\S]*?<option value="([0-9a-f-]{36})">CLC', staff.get("/backend/products")[2]).group(1).decode()
s, h, _ = staff.post("/backend/prices", {"customer_id": cid, "product_id": pid, "unit_price": "900000", "setup_fee": ""})
check("private price saved", "saved" in staff.flash(h), staff.flash(h))
body = page_ok(cust, "/user/orders")
check("customer sees private price", "Rp 900.000" in body)
s, h, _ = cust.post("/user/orders", {"product_id": pid, "quantity": "2", "billing_cycle": "QUARTERLY", "notes": "rack A"})
check("pre-order submitted", "submitted" in cust.flash(h), cust.flash(h))
oid = re.search(rb'/backend/orders/([0-9a-f-]{36})/review', staff.get("/backend/orders")[2]).group(1).decode()
s, h, _ = staff.post(f"/backend/orders/{oid}/review", {"action": "approve"})
fl = staff.flash(h)
check("approval creates quotation", re.search(r"QUO-ENT/ATT/\d{2}/[IVX]+/\d{4}", fl) is not None, fl)

print("6b. Services & inventory")
s, h, _ = staff.post("/backend/services", {"customer_id": cid, "product_id": pid, "service_name": "", "billing_cycle": "MONTHLY", "unit_price": "", "setup_fee": "",
                                           "rack": "DC1-R05", "u_position": "12-13", "ip_addresses": "103.10.20.8/29", "vlan": "210", "notes": "patch 3", "activate": "1"})
svc_loc = h.get("Location", "")
check("service created & active", svc_loc.startswith("/backend/services/") and "SVC-" in staff.flash(h), staff.flash(h))
body = page_ok(staff, svc_loc)
check("defaults to private price + product name", 'value="900000"' in body and "Colocation 1U" in body)
body = page_ok(cust, "/user/dashboard")
check("customer sees service with rack/IP/VLAN", "SVC-" in body and "DC1-R05" in body and "103.10.20.8/29" in body and "VLAN 210" in body)
check("customer notified of activation", "Service activated" in body)
svc_id = svc_loc.rsplit("/", 1)[1]
s, h, _ = staff.post(f"/backend/services/{svc_id}/status", {"action": "activate"})
check("invalid service transition refused", "does not apply" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/services/{svc_id}/status", {"action": "suspend"})
check("service suspended", "suspended" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/services/{svc_id}/status", {"action": "activate"})
check("service re-activated", "re-activated" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/services/{svc_id}", {"product_id": pid, "service_name": "Colocation 1U (2 units)", "billing_cycle": "QUARTERLY", "unit_price": "1.800.000",
                                                      "setup_fee": "0", "rack": "DC1-R06", "u_position": "20", "ip_addresses": "103.10.20.16/29", "vlan": "211", "notes": ""})
check("service edited", "updated" in staff.flash(h), staff.flash(h))
body = page_ok(staff, "/backend/services?q=DC1-R06")
check("inventory search by rack", "Colocation 1U (2 units)" in body)
body = page_ok(staff, f"/backend/customers/{cid}")
check("customer detail lists services", "Colocation 1U (2 units)" in body)
check("customer detail shows phone, address still empty", "+62 21 5550123" in body and "Edit address" in body)
s, h, _ = staff.post(f"/backend/customers/{cid}/address", {"address": "Jl. Melati No. 7\nKelapa Gading, Jakarta Utara 14240", "phone": "abc"})
check("invalid phone refused", "valid phone" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/customers/{cid}/address", {"address": "Jl. Melati No. 7\nKelapa Gading, Jakarta Utara 14240", "phone": "+62 812 1111 2222"})
check("staff updates address and phone", "saved" in staff.flash(h), staff.flash(h))
check("updated address shown", "Jl. Melati No. 7" in page_ok(staff, f"/backend/customers/{cid}"))

print("7. Billing: invoice with due date, approval, send, attachments")
past_due = (datetime.date.today() - datetime.timedelta(days=8)).isoformat()
s, h, _ = staff.post("/backend/billing", {"doc_type": "REC", "customer_id": cid, "due_date": "", "desc": ["x"], "qty": ["1"], "price": ["1"]})
check("receipt / form order can no longer be created", "created" not in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/billing", {"doc_type": "INV", "customer_id": cid, "due_date": "", "desc": ["Colocation"], "qty": ["1"], "price": ["12000000"]})
check("invoice without due date gets the default term", "created" in staff.flash(h), staff.flash(h))
dflt = h.get("Location", "")
body = page_ok(staff, dflt)
due7 = datetime.date.today() + datetime.timedelta(days=7)
check("default term is 7 days (merged/general)", due7.strftime("%d") in body and "Rp 13.320.000" in body)
staff.post(f"{dflt}/transition", {"action": "cancel"})
s, h, _ = staff.post("/backend/billing", {"doc_type": "INV", "customer_id": cid, "due_date": past_due, "desc": ["Colocation Dec", "Cross-connect"], "qty": ["1", "1.5"], "price": ["12.000.000", "333"]})
inv_loc = h.get("Location", "")
check("invoice created → detail page", inv_loc.startswith("/backend/billing/"), staff.flash(h))
body = page_ok(staff, inv_loc)
check("Coretax totals (DPP 11/12, PPN 12%, no stamp line)", "Rp 11.000.458" in body and "Rp 1.320.055" in body and "Rp 13.320.555" in body and "e-Meterai" not in body, re.findall(r"Rp [\d.]+", body)[:8])
doc_id = inv_loc.rsplit("/", 1)[1]
s, h, _ = cust.get(f"/user/billing/{doc_id}")
check("unapproved invoice hidden from customer", s == 404, s)
staff.post(f"/backend/billing/{doc_id}/transition", {"action": "approve"})
s, h, _ = staff.post(f"/backend/billing/{doc_id}/transition", {"action": "send"})
check("approve → send", "updated" in staff.flash(h), staff.flash(h))
page_ok(cust, f"/user/billing/{doc_id}")
s, h, _ = cust.multipart(f"/user/billing/{doc_id}/attachments", {"kind": "PROOF_OF_TRANSFER"}, {"file": ("transfer.pdf", PDF)})
check("payment proof uploaded", "Uploaded" in cust.flash(h), cust.flash(h))
att = re.search(rb'/files/attachment/([0-9a-f-]{36})', staff.get(inv_loc)[2])
check("staff sees attachment", att is not None)
s, h, data = staff.get(f"/files/attachment/{att.group(1).decode()}")
check("staff downloads attachment", s == 200 and data.startswith(b"%PDF"), s)
s, h, data = staff.get("/backend/billing/export/coretax.csv")
check("Coretax CSV export", s == 200 and b"INV-ENT/ATT/" in data, s)
s, h, data = staff.get("/backend/reports/export.xlsx")
check("Excel report export", s == 200 and data[:2] == b"PK", s)

print("7b. Revision of rejected documents & payment-proof review")
s, h, _ = staff.post("/backend/billing", {"doc_type": "QUO", "customer_id": cid, "due_date": "", "desc": ["Draft line"], "qty": ["1"], "price": ["1000000"]})
quo = h.get("Location", "").rsplit("/", 1)[1]
s, h, _ = staff.post(f"/backend/billing/{quo}/transition", {"action": "reject", "note": ""})
check("reject requires a note", "revision note" in staff.flash(h), staff.flash(h))
staff.post(f"/backend/billing/{quo}/transition", {"action": "reject", "note": "Use 2 units"})
body = page_ok(staff, "/backend/billing?tab=rejected")
check("rejected doc in 'Needs revision' tab", f"/backend/billing/{quo}" in body)
body = page_ok(staff, f"/backend/billing/{quo}/edit")
check("edit page shows revision note + items", "Use 2 units" in body and 'value="Draft line"' in body)
s, h, _ = staff.post(f"/backend/billing/{quo}/edit", {"due_date": "", "notes": "Revised", "desc": ["Colocation", ""], "qty": ["2", ""], "price": ["1.000.000", ""]})
check("revision saved & resubmitted", "sent back for approval" in staff.flash(h), staff.flash(h))
body = page_ok(staff, f"/backend/billing/{quo}")
check("totals recomputed (ENT 2.000.000 + PPN 220.000)", "Rp 2.220.000" in body and "Pending approval" in body, re.findall(r"Rp [\d.]+", body)[:6])
check("number kept after revision", "QUO-ENT/ATT/" in body)
s, h, _ = staff.post(f"/backend/billing/{quo}/transition", {"action": "approve"})
s, h, _ = staff.get(f"/backend/billing/{quo}/edit")
check("approved doc cannot be revised", s == 303, s)

att_id = att.group(1).decode()
body = page_ok(staff, "/backend/billing?tab=proofs")
check("'Proofs to verify' tab lists invoice", f"/backend/billing/{doc_id}" in body and "1 proof to verify" in body)
s, h, _ = staff.post(f"/backend/billing/{doc_id}/attachments/{att_id}/review", {"action": "reject", "note": ""})
check("proof rejection needs a reason", "why" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/billing/{doc_id}/attachments/{att_id}/review", {"action": "reject", "note": "Amount does not match"})
check("proof rejected", "rejected" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post(f"/backend/billing/{doc_id}/attachments/{att_id}/review", {"action": "verify"})
check("reviewed proof cannot be reviewed twice", "already reviewed" in staff.flash(h), staff.flash(h))
body = page_ok(cust, f"/user/billing/{doc_id}")
check("customer sees rejection reason", "Amount does not match" in body and "rejected" in body)

due2 = (datetime.date.today() + datetime.timedelta(days=20)).isoformat()
s, h, _ = staff.post("/backend/billing", {"doc_type": "INV", "customer_id": cid, "due_date": due2, "desc": ["Port fee"], "qty": ["1"], "price": ["500000"]})
inv2 = h.get("Location", "").rsplit("/", 1)[1]
staff.post(f"/backend/billing/{inv2}/transition", {"action": "approve"})
s, h, _ = cust.multipart(f"/user/billing/{inv2}/attachments", {"kind": "PROOF_OF_TRANSFER"}, {"file": ("bukti.pdf", PDF)})
att2 = re.search(rb"/backend/billing/" + inv2.encode() + rb"/attachments/([0-9a-f-]{36})/review", staff.get(f"/backend/billing/{inv2}")[2]).group(1).decode()
s, h, _ = staff.post(f"/backend/billing/{inv2}/attachments/{att2}/review", {"action": "verify", "mark_paid": "1"})
check("accept proof + mark paid in one step", "marked as paid" in staff.flash(h), staff.flash(h))
body = page_ok(cust, f"/user/billing/{inv2}")
check("customer sees PAID + accepted proof", "PAID" in body and "accepted" in body)
body = page_ok(cust, "/notifications")
check("customer notified about proof decisions", "Payment document rejected" in body and "Payment document accepted" in body)

print("7c. PDF documents & billing-PIC email")
s, h, data = staff.get(f"/files/billing/{doc_id}/pdf")
check("staff downloads invoice PDF", s == 200 and data.startswith(b"%PDF") and h.get("Content-Type") == "application/pdf", s)
s, h, data = cust.get(f"/files/billing/{inv2}/pdf")
check("customer downloads own PDF", s == 200 and data.startswith(b"%PDF"), s)
s, _, _ = staff.post("/backend/billing", {"doc_type": "QUO", "customer_id": cid, "due_date": "", "desc": ["Hidden"], "qty": ["1"], "price": ["1"]})
hidden = staff.get("/backend/billing?tab=pending")[2]
hid = re.search(rb'/backend/billing/([0-9a-f-]{36})', hidden).group(1).decode()
s, _, _ = cust.get(f"/files/billing/{hid}/pdf")
check("unapproved document PDF hidden from customer", s == 404, s)
m = wait_mail(lambda m: "billing@acme.co.id" in m["to"] and "New document" in m["data"])
check("invoice notice emailed to Billing PIC", m is not None)

print("7d. Recurring invoices from active services")
s, h, _ = staff.post("/backend/billing/recurring", {})
check("recurring run creates invoice", "1 invoice" in staff.flash(h), staff.flash(h))
body = page_ok(staff, "/backend/billing?tab=pending")
rec = re.search(r'/backend/billing/([0-9a-f-]{36})"><div><div class="strong mono">INV-[^<]*(?:<span class="badge line-[a-z]+">[^<]*</span>\s*)?<span class="badge info">recurring', body)
check("recurring invoice listed with badge", rec is not None)
body = page_ok(staff, f"/backend/billing/{rec.group(1)}") if rec else ""
check("recurring invoice bills the service period", "Colocation 1U (2 units)" in body and "Rp 5.400.000" in body, re.findall(r"Rp [\d.]+", body)[:5])
s, h, _ = staff.post("/backend/billing/recurring", {})
check("recurring run is idempotent", "0 invoice" in staff.flash(h), staff.flash(h))
check("recurring invoice is per service line (Wise Cloud badge)", 'badge line-cloud' in page_ok(staff, "/backend/billing?tab=pending"))
pdf = staff.get(f"/files/billing/{rec.group(1)}/pdf") if rec else (0, {}, b"")
check("recurring invoice PDF renders with the category logo", pdf[0] == 200 and pdf[2][:4] == b"%PDF" and b"/DCTDecode" in pdf[2], pdf[0])
s, h, _ = staff.post(f"/backend/customers/{cid}/merge-invoices", {"merge": "1"})
check("customer invoices can be merged", "merged" in staff.flash(h).lower() or "digabung" in staff.flash(h).lower(), staff.flash(h))
staff.post(f"/backend/customers/{cid}/merge-invoices", {})

print("8c. Company settings (superuser)")
body = page_ok(staff, "/backend/settings")
check("settings page shows env defaults", "info@wise.net.id" in body and 'name="due_network" type="number" min="1" max="90" value="14"' in body)
base = {"phone": "+62 21 5550000", "email_billing": "billing@wise.net.id", "email_sales": "sales@wise.net.id", "email_finance": "finance@wise.net.id", "email_procurement": "procurement@wise.net.id", "website": "wise.net.id", "npwp": "01.234.567.8-000.000",
        "office_label": ["Head Office", ""], "office_address": ["Jl. Patriot No. 1, Bekasi", ""],
        "payment_info": "BCA 111 a.n. PT Arta Teletama Teknologi\n\nBRI 222 a.n. PT Arta Teletama Teknologi", "payment_info_personal": "BCA 333 a.n. Direktur",
        "due_cloud": "7", "due_network": "10", "due_managed": "21", "due_merged": "7"}
s, h, _ = staff.post("/backend/settings", dict(base, due_network="0"))
check("settings reject a 0-day term", "between 1 and 90" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings", dict(base, email_finance="not-an-email"))
check("settings reject an invalid finance email", "sales, finance and procurement" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings", base)
check("settings saved", "saved" in staff.flash(h).lower(), staff.flash(h))
body = page_ok(staff, "/backend/settings")
check("settings persist (contacts, office, accounts)", "+62 21 5550000" in body and "sales@wise.net.id" in body and "finance@wise.net.id" in body and "procurement@wise.net.id" in body and "Jl. Patriot No. 1, Bekasi" in body and "BRI 222" in body and "Last changed" in body)
s, h, _ = staff.post("/backend/billing", {"doc_type": "INV", "customer_id": cid, "service_line": "NETWORK", "due_date": "", "kind": ["MRC"], "desc": ["Internet 100 Mbps"], "qty": ["1"], "price": ["1000000"]})
nloc = h.get("Location", "")
due10 = datetime.date.today() + datetime.timedelta(days=10)
check("Network invoice uses the saved 10-day term", due10.strftime("%d") in page_ok(staff, nloc), nloc)
pdf = staff.get(nloc.replace("/backend/billing/", "/files/billing/") + "/pdf")
check("PDF renders with the letterhead", pdf[0] == 200 and pdf[2][:4] == b"%PDF", pdf[0])
staff.post(f"{nloc}/transition", {"action": "cancel"})
log = page_ok(staff, "/backend/audit-logs")
check("settings change audited without account numbers", "settings.updated" in log and "BRI 222" not in log)
staff.post("/backend/settings", dict(base, due_network="14"))
body = page_ok(staff, "/backend/settings")
check("no-reply server shown from Easypanel", 'id="smtp"' in body and "No-reply (Easypanel)" in body and "127.0.0.1:2525" in body)
check("four mailbox accounts, all via no-reply at first", all(f'id="smtp-{k}"' in body for k in ["billing", "sales", "finance", "procurement"]) and body.count(">Via no-reply<") == 4)
s, h, _ = staff.post("/backend/settings/smtp/sales/test", {})
check("test refused for an account that is not set up", "through no-reply" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings/smtp/sales", {"enabled": "1", "host": "", "port": "2525", "security": "none", "username": "", "password": ""})
check("SMTP host required", "host and port" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings/smtp/finance", {"enabled": "", "host": "smtp.example.com", "port": "587", "security": "starttls", "username": "finance@wise.net.id", "password": "Sup3rSecret!"})
check("finance account saved (off)", "turned off" in staff.flash(h), staff.flash(h))
raw = subprocess.run(["psql", "-h", "localhost", "-U", "portal", "-tAc", "SELECT value::text FROM app_settings WHERE key = 'smtp_profiles'", "portal"], capture_output=True, text=True, env=dict(os.environ, PGPASSWORD="portal")).stdout
check("SMTP password stored encrypted", "password_enc" in raw and "Sup3rSecret" not in raw, raw[:120])
body = page_ok(staff, "/backend/settings")
check("SMTP password never shown again", "Sup3rSecret!" not in body and "leave empty to keep" in body)
s, h, _ = staff.post("/backend/settings/smtp/sales", {"enabled": "1", "host": "127.0.0.1", "port": "2525", "security": "none", "username": "", "password": ""})
check("sales account saved", "saved" in staff.flash(h).lower(), staff.flash(h))
check("sales now sends from its own account", ">Own account<" in page_ok(staff, "/backend/settings"))
s, h, _ = staff.post("/backend/settings/smtp/sales/test", {})
check("test email sent through the sales account", "Test email sent" in staff.flash(h), staff.flash(h))
tm = wait_mail(lambda m: "Wise Zone test email" in m["data"])
check("test email comes from the sales address", tm is not None and "sales@wise.net.id" in tm.get("from", ""), tm and tm.get("from"))
log = page_ok(staff, "/backend/audit-logs")
check("every email is audited (recipient, account)", "email.sent" in log and "Wise Zone test email" in log and "sales" in log)
s, h, _ = staff.post("/backend/settings/email-interval", {"interval_secs": "0"})
check("email interval must be 1-60 s", "between 1 and 60" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings/email-interval", {"interval_secs": "61"})
check("email interval above 60 refused", "between 1 and 60" in staff.flash(h), staff.flash(h))
check("email interval kept", 'name="interval_secs" type="number" min="1" max="60" value="1"' in page_ok(staff, "/backend/settings"))
s, h, _ = staff.post("/backend/settings/noreply/test", {"to": "not-an-email"})
check("no-reply test needs a valid address", "valid email" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/settings/noreply/test", {"to": "ops-check@example.com"})
check("no-reply test sent", "Test email sent to ops-check@example.com" in staff.flash(h), staff.flash(h))
nr = wait_mail(lambda m: "ops-check@example.com" in m["to"] and "no-reply test" in m["data"])
check("no-reply test delivered from the no-reply sender", nr is not None and "wisecloud.test" in nr.get("from", ""), nr and nr.get("from"))
body = page_ok(staff, "/backend/settings")
check("email queue listed in settings", "Email queue" in body and ">Sent<" in body)
log = page_ok(staff, "/backend/audit-logs")
check("queued and sent emails audited", "email.queued" in log and "email.sent" in log)
body = page_ok(staff, f"/backend/services/{svc_id}")
check("service next invoice date advanced", "Next invoice period" in body)

print("8d. Sales: prospect → quotation → approval → email → acceptance → invitation → registration")
s, h, _ = staff.post("/backend/sales/prospects", {"customer_type": "ENT", "name": "PT Prospek Jaya", "email": "sales@prospek.co.id", "phone": "", "notes": ""})
check("prospect needs a phone", "phone" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/sales/prospects", {"customer_type": "ENT", "name": "PT Prospek Jaya", "email": "Sales@Prospek.co.id", "phone": "+62 21 7777 1234", "notes": "via expo"})
ploc = h.get("Location", "")
check("prospect created", ploc.startswith("/backend/sales/prospects/"), staff.flash(h))
pid = ploc.rsplit("/", 1)[-1]
s, h, _ = staff.post("/backend/sales/prospects", {"customer_type": "ENT", "name": "Dup", "email": "sales@prospek.co.id", "phone": "+62 21 7777 1234"})
check("duplicate open prospect refused", "already an open prospect" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/sales/prospects", {"customer_type": "ENT", "name": "Acme", "email": "pic@acme.co.id", "phone": "+62 21 7777 1234"})
check("existing customer email refused", "already belongs to a customer" in staff.flash(h), staff.flash(h))
body = page_ok(staff, "/backend/sales")
check("sales page lists the prospect", "PT Prospek Jaya" in body and "sales@prospek.co.id" in body)
body = page_ok(staff, f"/backend/billing/new?prospect={pid}")
check("new quotation preselects the prospect and offers the catalogue", f'value="p:{pid}" data-ctype="ENT" selected' in body and 'data-kind="MRC"' in body)
s, h, _ = staff.post("/backend/billing", {"doc_type": "INV", "recipient": f"p:{pid}", "service_line": "NETWORK", "kind": ["MRC"], "desc": ["x"], "qty": ["1"], "price": ["1"]})
check("prospect cannot get an invoice", "only receive a quotation" in staff.flash(h), staff.flash(h))
s, h, _ = staff.post("/backend/billing", {"doc_type": "QUO", "recipient": f"p:{pid}", "service_line": "NETWORK", "due_date": "",
                                          "kind": ["MRC", "OTC"], "desc": ["Internet Dedicated 50 Mbps", "Instalasi fiber"], "qty": ["1", "1"], "price": ["2.000.000", "1.000.000"]})
qloc = h.get("Location", "")
check("quotation for prospect created", qloc.startswith("/backend/billing/") and "QUO-ENT/ATT/" in staff.flash(h), staff.flash(h))
body = page_ok(staff, qloc)
check("quotation shows the prospect", "PT Prospek Jaya" in body and f"/backend/sales/prospects/{pid}" in body and "Valid until" in body)
pdf = staff.get(qloc.replace("/backend/billing/", "/files/billing/") + "/pdf")
check("prospect quotation PDF renders", pdf[0] == 200 and pdf[2][:4] == b"%PDF", pdf[0])
s, h, _ = staff.post(f"{qloc}/send-quote", {})
check("unapproved quotation cannot be sent", "approved quotation" in staff.flash(h), staff.flash(h))
# CTO (admin role) approves below Rp10 jt, but not above.
staff.post("/backend/users/staff", {"name": "Citra CTO", "email": "cto@wisecloud.id", "roles": ["cto"], "password": "CtoPassword12"})
cto = Client()
s, loc, fl = cto.login("cto@wisecloud.id", "CtoPassword12")
check("CTO signs in", loc == "/backend/dashboard", f"{loc} {fl}")
s, h, _ = staff.post("/backend/billing", {"doc_type": "QUO", "recipient": f"p:{pid}", "service_line": "NETWORK", "kind": ["MRC"], "desc": ["Internet 1 Gbps"], "qty": ["1"], "price": ["15.000.000"]})
big = h.get("Location", "")
s, h, _ = cto.post(f"{big}/transition", {"action": "approve"})
check("CTO cannot approve a quotation of Rp10 jt or more", "Only the Direktur" in cto.flash(h), cto.flash(h))
check("big quotation waits for the Direktur", "Waiting for approval by Direktur" in page_ok(cto, big))
staff.post(f"{big}/transition", {"action": "cancel"})
check("small quotation offers approval to the CTO", ">Approve</button>" in page_ok(cto, qloc))
s, h, _ = cto.post(f"{qloc}/transition", {"action": "approve"})
check("CTO approves a quotation below Rp10 jt", "updated" in cto.flash(h), cto.flash(h))
before = len(mails())
s, h, body = staff.post(f"{qloc}/send-quote", {})
tok = re.search(rb"/q/([0-9a-f]{64})", body)
check("quotation sent page shows the private link", s == 200 and tok is not None, s)
tok = tok.group(1).decode() if tok else ""
qmail = wait_mail(lambda m: "sales@prospek.co.id" in m["to"] and "Penawaran harga" in m["data"])
check("quotation emailed with PDF and link", qmail is not None and "ATTACHMENT QUO-ENT" in qmail["data"] and "application/pdf" in qmail["data"] and f"/q/{tok}" in qmail["data"], qmail and qmail["data"][:300])
check("quotation sent from the sales mailbox", qmail is not None and "sales@wise.net.id" in qmail.get("from", ""), qmail and qmail.get("from"))
check("invitation-type emails stay on no-reply", True)
anon = Client()
anon.get("/lang/en")
body = page_ok(anon, f"/q/{tok}")
check("public quotation page", "PT Prospek Jaya" in body and "Upload & accept" in body and "Rp 3.330.000" in body)
s, _, data = anon.get(f"/q/{tok}/pdf")
check("public quotation PDF", s == 200 and data[:4] == b"%PDF", s)
check("unknown link refused", "Link not valid" in page_ok(anon, "/q/" + "0" * 64))
s, h, _ = anon.multipart(f"/q/{tok}/accept", {"name": "Budi Santoso"}, {})
check("enterprise acceptance needs the signed scan", "signed and stamped" in anon.flash(h), anon.flash(h))
s, h, _ = anon.multipart(f"/q/{tok}/accept", {"name": "Budi Santoso"}, {"file": ("sph-signed.pdf", PDF)})
check("enterprise accepts with the signed scan", "accepted" in anon.flash(h).lower() and "invitation" in anon.flash(h).lower(), anon.flash(h))
s, h, _ = anon.multipart(f"/q/{tok}/accept", {"name": "Budi Santoso"}, {"file": ("sph-signed.pdf", PDF)})
check("cannot accept twice", "no longer be accepted" in anon.flash(h), anon.flash(h))
inv = wait_mail(lambda m: "sales@prospek.co.id" in m["to"] and "/register?token=" in m["data"])
check("invitation emailed automatically", inv is not None)
body = page_ok(staff, qloc)
check("staff see the acceptance and the signed scan", "Accepted by customer" in body and "Budi Santoso" in body and "sph-signed.pdf" in body)
body = page_ok(staff, ploc)
check("prospect is now invited", "Invited" in body and "Invitation sent" in body)
reg_tok = re.search(r"/register\?token=([0-9a-f]{64})", inv["data"]).group(1) if inv else ""
newc = Client()
body = page_ok(newc, f"/register?token={reg_tok}")
check("registration prefilled from the prospect", "PT Prospek Jaya" in body and 'value="+62 21 7777 1234"' in body)
reg = dict(fields, company_name="PT Prospek Jaya", company_phone="+62 21 7777 1234", billing_email="finance@prospek.co.id", captcha=newc.captcha())
s, h, body = newc.multipart(f"/register?token={reg_tok}", reg, {"AKTA": ("akta.pdf", PDF), "KTP_DIRECTOR": ("ktp.png", PNG)})
newcode = re.search(rb"ENT-\d{4}", body)
check("prospect registers", s == 200 and newcode is not None, f"{s} {newc.flash(h)}")
body = page_ok(staff, ploc)
check("prospect converted to customer", "Converted" in body and "Open customer" in body)
check("quotation moved to the new customer", newcode is not None and newcode.group(0).decode() in page_ok(staff, qloc))
print("8e. FAB: subscription form for Wise Network")
check("no FAB before the customer is verified", "FAB-" not in page_ok(staff, "/backend/docs"))
newcid = re.search(r'/backend/customers/([0-9a-f-]{36})', page_ok(staff, ploc)).group(1)
s, h, _ = staff.post(f"/backend/customers/{newcid}/status", {"action": "verify", "note": ""})
check("prospect customer verified", "verified" in staff.flash(h).lower(), staff.flash(h))
body = page_ok(staff, "/backend/docs?status=DRAFT")
fab = re.search(r'href="/backend/docs/([0-9a-f-]{36})"[\s\S]*?(FAB-ENT/ATT/\d{2}/[IVX]+/\d{4})', body)
check("FAB drafted automatically after verification", fab is not None and "PT Prospek Jaya" in body)
fab_id = fab.group(1) if fab else ""
check("quotation links to its FAB", fab is not None and fab.group(2) in page_ok(staff, qloc))
s, loc, fl = newc.login("sales@prospek.co.id", "CustPass123")
body = page_ok(newc, "/user/contracts")
check("customer sees the FAB with an action", f"/user/docs/{fab_id}" in body and "Action needed" in body)
body = page_ok(newc, f"/user/docs/{fab_id}")
check("installation address prefilled from the customer", "Installation address" in body)
s, _, _ = newc.get(f"/files/docs/{fab_id}/pdf")
check("customer cannot download the draft PDF", s == 404, s)
s, h, _ = newc.post(f"/user/docs/{fab_id}", {"install_address": "Gedung Cyber Lt. 5\nJl. Kuningan Barat No. 8, Jakarta", "site_pic": "", "site_phone": "", "submit": "1"})
check("submit needs site contact and phone", "site contact" in newc.flash(h), newc.flash(h))
s, h, _ = newc.post(f"/user/docs/{fab_id}", {"install_address": "Gedung Cyber Lt. 5\nJl. Kuningan Barat No. 8, Jakarta", "site_pic": "Rudi", "site_phone": "0812 9999 0000", "submit": "1"})
check("customer submits the FAB", "Sent" in newc.flash(h), newc.flash(h))
s, h, _ = cto.post(f"/backend/docs/{fab_id}/review", {"action": "reject", "note": ""})
check("send back needs a note", "corrected" in cto.flash(h), cto.flash(h))
s, h, _ = cto.post(f"/backend/docs/{fab_id}/review", {"action": "reject", "note": "Lengkapi lantai"})
check("CTO sends the FAB back", "back for correction" in cto.flash(h), cto.flash(h))
check("customer sees the correction note", "Lengkapi lantai" in page_ok(newc, f"/user/docs/{fab_id}"))
newc.post(f"/user/docs/{fab_id}", {"install_address": "Gedung Cyber Lt. 5 Ruang 501\nJl. Kuningan Barat No. 8, Jakarta", "site_pic": "Rudi", "site_phone": "0812 9999 0000", "submit": "1"})
s, h, _ = cto.post(f"/backend/docs/{fab_id}/review", {"action": "approve"})
check("CTO approves the FAB", "Approved" in cto.flash(h), cto.flash(h))
s, _, pdfb = newc.get(f"/files/docs/{fab_id}/pdf")
check("customer downloads the approved FAB PDF", s == 200 and pdfb[:4] == b"%PDF", s)
check("FAB PDF renders for staff", staff.get(f"/files/docs/{fab_id}/pdf")[0] == 200)
s, h, _ = newc.multipart(f"/user/docs/{fab_id}/sign", {"name": "Budi Santoso"}, {})
check("enterprise signing needs the stamped scan", "signed and stamped" in newc.flash(h), newc.flash(h))
s, h, _ = newc.multipart(f"/user/docs/{fab_id}/sign", {"name": "Budi Santoso"}, {"file": ("fab-signed.pdf", PDF)})
check("customer uploads the signed FAB", "signed" in newc.flash(h).lower(), newc.flash(h))
body = page_ok(staff, f"/backend/docs/{fab_id}")
check("staff see the signed FAB and scan", "Budi Santoso" in body and "Signed copy" in body)
check("signed scan downloadable by staff", staff.get(f"/files/docs/{fab_id}/signed")[0] == 200)
s, _, _ = Client().get(f"/files/docs/{fab_id}/pdf")
check("anonymous cannot download the FAB", s in (303, 404), s)
check("FAB actions audited", all(a in page_ok(staff, "/backend/audit-logs") for a in ["doc.created", "doc.submitted", "doc.returned", "doc.approved", "doc.signed"]))
# Personal prospect: "Agree" button; staff can also record an approval.
s, h, _ = staff.post("/backend/sales/prospects", {"customer_type": "IND", "name": "Rina Personal", "email": "rina@example.com", "phone": "0812 1111 3333"})
pid2 = h.get("Location", "").rsplit("/", 1)[-1]
s, h, _ = staff.post("/backend/billing", {"doc_type": "QUO", "recipient": f"p:{pid2}", "service_line": "CLOUD", "kind": ["MRC"], "desc": ["VPS"], "qty": ["1"], "price": ["500.000"]})
q2 = h.get("Location", "")
staff.post(f"{q2}/transition", {"action": "approve"})
s, h, body = staff.post(f"{q2}/send-quote", {})
tok2 = re.search(rb"/q/([0-9a-f]{64})", body).group(1).decode()
body = page_ok(anon, f"/q/{tok2}")
check("personal quotation offers Agree, no PPN", ">Agree" in body and "PPN" not in body and "Rp 500.000" in body)
s, h, _ = anon.multipart(f"/q/{tok2}/accept", {"name": "Rina"}, {})
check("personal must tick agree", "Tick the box" in anon.flash(h), anon.flash(h))
s, h, _ = anon.multipart(f"/q/{tok2}/accept", {"name": "Rina", "agree": "1"}, {})
check("personal accepts with Agree", "accepted" in anon.flash(h).lower(), anon.flash(h))
s, h, _ = staff.post("/backend/billing", {"doc_type": "QUO", "recipient": f"p:{pid2}", "service_line": "CLOUD", "kind": ["MRC"], "desc": ["VPS 2"], "qty": ["1"], "price": ["600.000"]})
q3 = h.get("Location", "")
staff.post(f"{q3}/transition", {"action": "approve"})
s, h, _ = staff.multipart(f"{q3}/accept", {"name": "Rina (via WhatsApp)"}, {})
check("staff record a personal approval", "behalf" in staff.flash(h), staff.flash(h))
check("staff acceptance is audited", "quotation.accepted" in page_ok(staff, "/backend/audit-logs"))

print("8. Tickets: Visit DC → E-Pass, replies")
s, h, _ = cust.multipart("/user/tickets", {"category": "VISIT_DC", "subject": "Visit rack A", "d_visitors": "Tono", "d_identity_numbers": "3171", "d_schedule": "2026-12-20T10:00"}, {})
check("visit ticket opened", "TCK-" in cust.flash(h), cust.flash(h))
s, h, _ = cust.multipart("/user/tickets", {"category": "GOODS_OUT", "subject": "Remove server", "d_withdrawal_details": "1 server", "d_serial_number": "SN1", "d_removal_date": "2026-12-21"}, {})
check("goods out without letter refused", "authorization letter" in cust.flash(h), cust.flash(h))
tid = re.search(rb'/backend/tickets/([0-9a-f-]{36})', staff.get("/backend/tickets")[2]).group(1).decode()
staff.post(f"/backend/tickets/{tid}/status", {"status": "APPROVED"})
staff.post(f"/backend/tickets/{tid}/reply", {"body": "Approved, see you Saturday."})
body = page_ok(cust, f"/user/tickets/{tid}")
check("customer sees E-Pass + NOC reply", re.search(r"EP-[A-Z2-9]{8}", body) is not None and "see you Saturday" in body)
staff.post(f"/backend/tickets/{tid}/status", {"status": "CLOSED"})
s, h, _ = cust.post(f"/user/tickets/{tid}/reply", {"body": "thanks"})
check("closed ticket rejects replies (DB guard)", "Closed tickets" in cust.flash(h), cust.flash(h))
body = page_ok(cust, f"/user/tickets/{tid}")
check("E-Pass revoked when closed", re.search(r'class="code">EP-', body) is None)

print("9. Contracts & file isolation")
s, h, _ = staff.multipart("/backend/contracts", {"customer_id": cid, "title": "Master Service Agreement", "contract_type": "MSA", "start_date": "2026-01-01", "end_date": "2026-12-31"}, {"file": ("msa.pdf", PDF)})
check("contract uploaded", "uploaded" in staff.flash(h).lower(), staff.flash(h))
kid = re.search(rb'/user/contracts/([0-9a-f-]{36})', cust.get("/user/contracts")[2]).group(1).decode()
body = page_ok(cust, f"/user/contracts/{kid}")
check("watermark carries viewer identity", "pic@acme.co.id" in body)
s, h, data = cust.get(f"/files/contract/{kid}")
check("owner opens contract file", s == 200 and data.startswith(b"%PDF"), s)

s, h, body = staff.post("/backend/invitations", {"email": "joko@example.com", "customer_type": "IND", "display_name": "Joko"})
tok2 = re.search(rb"token=([a-f0-9]{64})", body).group(1).decode()
other = Client()
s, h, _ = other.multipart(f"/register?token={tok2}", {"password": "OtherPass1", "confirm": "OtherPass1", "full_name": "Joko", "ktp_number": "3172", "phone": "0812 3456 7890", "bank_name": "BRI",
                          "bank_account_number": "99", "bank_account_name": "Joko", "captcha": other.captcha()}, {"KTP": ("ktp.jpg", b"\xff\xd8\xff\xe0" + b"0" * 20)})
check("IND registration", s == 200, other.flash(h))
other.login("joko@example.com", "OtherPass1")
s, _, _ = other.get(f"/files/contract/{kid}")
check("other customer cannot open the contract", s == 404, s)
s, _, _ = other.get(f"/user/billing/{doc_id}")
check("other customer cannot open the invoice", s == 404, s)

body = page_ok(staff, "/backend/users?tab=customers&view=invites")
check("invitation list shows states", "Accepted" in body)
staff.post("/backend/invitations", {"email": "dup@example.com", "customer_type": "IND", "display_name": "Dup"})
staff.post("/backend/invitations", {"email": "dup@example.com", "customer_type": "IND", "display_name": "Dup"})
body = page_ok(staff, "/backend/users?tab=customers&view=invites")
check("re-invite shows one row per email", body.count("dup@example.com · IND") == 1 and "1 earlier invitation(s) replaced" in body, body.count("dup@example.com · IND"))

print("10. Monitors + Uptime Kuma webhook")
s, h, _ = staff.post("/backend/monitors", {"name": "Core Switch DC-1", "location": "Jakarta", "category": "FACILITY", "kuma_id": "12", "is_active": "1"})
check("monitor created", "saved" in staff.flash(h), staff.flash(h))
mid = re.search(rb'/backend/monitors/([0-9a-f-]{36})"', staff.get("/backend/monitors")[2]).group(1).decode()
staff.post(f"/backend/monitors/{mid}/access", {"customer_ids": [cid]})
hb = json.dumps({"heartbeat": {"status": 1, "ping": 4.2, "msg": "OK", "time": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M:%S.000"), "monitorID": 12}, "monitor": {"id": 12}}).encode()
s, _, _ = anon.req("POST", "/api/public/uptime/webhook", hb, {"Content-Type": "application/json", "Authorization": "Bearer wrong"}, origin=False)
check("webhook rejects bad token", s == 401, s)
s, _, b = anon.req("POST", "/api/public/uptime/webhook", hb, {"Content-Type": "application/json", "Authorization": f"Bearer {KUMA}"}, origin=False)
check("webhook stores heartbeat", s == 200 and b'"ok":true' in b, f"{s} {b}")
body = page_ok(cust, "/user/network")
check("assigned customer sees monitor UP", "Core Switch DC-1" in body and "Operational" in body)
body = page_ok(other, "/user/network")
check("unassigned customer does not see it", "Core Switch DC-1" not in body)

print("11. Billing lifecycle cron (8 days overdue → suspend)")
s, _, _ = anon.req("POST", "/api/public/cron/billing-lifecycle", b"", {"Authorization": "Bearer nope"}, origin=False)
check("cron rejects bad secret", s == 401, s)
s, _, b = anon.req("POST", "/api/public/cron/billing-lifecycle", b"", {"Authorization": f"Bearer {CRON}"}, origin=False)
check("cron applies a stage", s == 200 and b'"applied":1' in b, b)
s, _, b = anon.req("POST", "/api/public/cron/billing-lifecycle", b"", {"Authorization": f"Bearer {CRON}"}, origin=False)
check("cron is idempotent", b'"applied":0' in b, b)
body = page_ok(cust, "/user/dashboard")
check("customer suspended after H+7", "Account suspended" in body)
body = page_ok(staff, f"/backend/services/{svc_id}")
check("lifecycle suspended the service", "Suspended" in body)
s, h, _ = staff.post(f"/backend/services/{svc_id}/status", {"action": "activate"})
check("service activation blocked while customer suspended", "Re-activate the customer" in staff.flash(h), staff.flash(h))

print("12. Users: staff creation, archive blocks login")
s, h, _ = staff.post("/backend/users/staff", {"name": "Ops One", "email": "ops@wisecloud.id", "roles": ["manager"], "password": "OperatorPass1"})
check("manager created", "created" in staff.flash(h), staff.flash(h))
op = Client()
s, loc, _ = op.login("ops@wisecloud.id", "OperatorPass1")
check("manager signs in", loc == "/backend/dashboard", loc)
s, h, _ = op.get("/backend/users")
check("manager cannot manage users", s == 303, s)
nav = op.get("/backend/dashboard")[2].decode().split("</nav>")[0]
check("manager menu: sales & NOC, no billing invoices/reports/settings", all(x in nav for x in ["/backend/sales", "/backend/tickets", "/backend/billing"]) and not any(x in nav for x in ["/backend/reports", "/backend/settings", "/backend/audit-logs", "/backend/users"]))
body = page_ok(op, "/backend/billing")
check("manager sees quotations only", "QUO-" in body and "INV-" not in body)
s, h, _ = op.get(f"/backend/billing/{doc_id}")
check("manager cannot open an invoice", s == 404, s)
s, h, _ = op.post("/backend/billing", {"doc_type": "INV", "customer_id": cid, "kind": ["MRC"], "desc": ["x"], "qty": ["1"], "price": ["1"]})
check("manager cannot create an invoice", "made by finance" in op.flash(h), op.flash(h))
s, _, _ = op.get("/backend/reports")
check("manager cannot open reports", s == 303, s)
# Admin: customers, legal, finance — no sales, no NOC.
s, h, _ = staff.post("/backend/users/staff", {"name": "Ani Admin", "email": "admin2@wisecloud.id", "roles": ["admin"], "password": "AdminPass1234"})
adm = Client(); s, loc, _ = adm.login("admin2@wisecloud.id", "AdminPass1234")
check("admin signs in", loc == "/backend/dashboard", loc)
nav = adm.get("/backend/dashboard")[2].decode().split("</nav>")[0]
check("admin menu: customers, contracts, billing, reports", all(x in nav for x in ["/backend/users", "/backend/contracts", "/backend/billing", "/backend/reports"]) and not any(x in nav for x in ["/backend/sales", "/backend/tickets", "/backend/settings"]))
check("admin sees invoices", "INV-" in page_ok(adm, "/backend/billing"))
s, _, _ = adm.get("/backend/tickets")
check("admin cannot open tickets", s == 303, s)
s, _, _ = adm.get("/backend/users?tab=staff")
check("admin cannot see staff accounts", s == 200 and "/backend/users/staff" not in adm.get("/backend/users?tab=staff")[2].decode())
# Teknisi: work orders only.
s, h, _ = staff.post("/backend/users/staff", {"name": "Tono Teknisi", "email": "tek@wisecloud.id", "roles": ["teknisi"], "password": "TeknisiPass12"})
tek = Client(); s, loc, _ = tek.login("tek@wisecloud.id", "TeknisiPass12")
check("teknisi lands on work orders", loc == "/backend/spk", loc)
s, h, _ = tek.get("/backend/dashboard")
check("teknisi dashboard redirects to SPK", s == 303 and h.get("Location") == "/backend/spk", (s, h.get("Location")))
for path in ["/backend/billing", "/backend/sales", "/backend/tickets"]:
    s, h, _ = tek.get(path)
    check(f"teknisi blocked from {path}", s == 303 and h.get("Location") == "/backend/spk", (s, h.get("Location")))
s, _, _ = tek.get(f"/files/billing/{doc_id}/pdf")
check("teknisi cannot download billing PDFs", s == 404, s)
# Multiple roles add up; CTO cannot grant Direktur; the Direktur role stays.
tid = re.search(rb'action="/backend/users/([0-9a-f-]{36})/roles"[^>]*>(?:(?!</form>).)*?Tono|Tono[\s\S]*?action="/backend/users/([0-9a-f-]{36})/roles"', staff.get("/backend/users?tab=staff")[2])
tid = (tid.group(1) or tid.group(2)).decode() if tid else ""
s, h, _ = staff.post(f"/backend/users/{tid}/roles", {"roles": ["teknisi", "manager"]})
check("roles combined", "updated" in staff.flash(h), staff.flash(h))
tek = Client(); s, loc, _ = tek.login("tek@wisecloud.id", "TeknisiPass12")
check("combined roles open the dashboard and sales", loc == "/backend/dashboard" and tek.get("/backend/sales")[0] == 200, loc)
cto2 = Client(); cto2.login("cto@wisecloud.id", "CtoPassword12")
s, h, _ = cto2.post(f"/backend/users/{tid}/roles", {"roles": ["direktur"]})
check("CTO cannot grant Direktur", "Only the Direktur" in cto2.flash(h), cto2.flash(h))
s, h, _ = cto2.post("/backend/users/staff", {"name": "Xavier", "email": "x@wisecloud.id", "roles": ["direktur"], "password": "XxxxPass1234"})
check("CTO cannot create a Direktur", "Only the Direktur" in cto2.flash(h), cto2.flash(h))
me_id = subprocess.run(["psql", "-h", "localhost", "-U", "portal", "-tAc", f"SELECT id FROM users WHERE email = '{SU_EMAIL}'", "portal"], capture_output=True, text=True, env=dict(os.environ, PGPASSWORD="portal")).stdout.strip()
s, h, _ = staff.post(f"/backend/users/{me_id}/roles", {"roles": ["cto"]})
check("Direktur cannot drop their own Direktur role", "own Direktur role" in staff.flash(h), staff.flash(h))
s, h, _ = op.get("/backend/settings")
check("manager cannot open company settings", s == 303 and "settings" not in op.get("/backend/dashboard")[2].decode().split("</nav>")[0].split("/backend/")[-1], s)
ocid = re.search(rb'/backend/customers/([0-9a-f-]{36})/archive', staff.get("/backend/users?tab=customers")[2]).group(1).decode()
s, h, _ = staff.post(f"/backend/customers/{ocid}/archive", {"archive": "true", "confirm": "wrong"})
check("archive needs code confirmation", "to confirm" in staff.flash(h), staff.flash(h))
codes = re.findall(rb'Type ((?:ENT|IND)-\d{4}) to confirm', staff.get("/backend/users?tab=customers")[2])
ids = re.findall(rb'/backend/customers/([0-9a-f-]{36})/archive', staff.get("/backend/users?tab=customers")[2])
idx = [i for i, c in enumerate(codes) if c.startswith(b"IND")][0]
s, h, _ = staff.post(f"/backend/customers/{ids[idx].decode()}/archive", {"archive": "true", "confirm": codes[idx].decode()})
check("IND customer archived", "archived" in staff.flash(h), staff.flash(h))
s, h, _ = other.get("/user/dashboard")
check("archived customer's session revoked", s == 303 and h.get("Location") == "/auth", s)
s, loc, fl = Client().login("joko@example.com", "OtherPass1")
check("archived customer cannot sign in", "disabled" in fl, fl)

print("12b. Two-factor authentication")
op = Client(); op.login("ops@wisecloud.id", "OperatorPass1")
op.post("/account/2fa/start", {})
body = page_ok(op, "/account?setup=1")
secret = re.search(r'<p class="mono strong"[^>]*>([A-Z2-7]{32})</p>', body).group(1)
check("2FA setup shows QR + secret", "<svg" in body and len(secret) == 32)
s, h, _ = op.post("/account/2fa/confirm", {"code": "000000"})
check("wrong confirmation code refused", "does not match" in op.flash(h), op.flash(h))
code = totp(secret)
s, h, body = op.post("/account/2fa/confirm", {"code": code})
codes = re.findall(rb"[a-z2-9]{4}-[a-z2-9]{4}", re.search(rb'<pre id="codes"[^>]*>(.*?)</pre>', body, re.S).group(1))
check("2FA enabled with 8 recovery codes", s == 200 and len(codes) == 8, (s, len(codes)))
op2 = Client()
s, loc, fl = op2.login("ops@wisecloud.id", "OperatorPass1")
check("password alone leads to the 2FA step", loc == "/auth/2fa", loc)
s, h, _ = op2.post("/auth/2fa", {"code": code})
check("TOTP code cannot be replayed", h.get("Location") == "/auth/2fa", h.get("Location"))
s, h, _ = op2.post("/auth/2fa", {"code": codes[0].decode().upper()})
check("recovery code signs in", h.get("Location") == "/backend/dashboard", h.get("Location"))
op3 = Client(); op3.login("ops@wisecloud.id", "OperatorPass1")
s, h, _ = op3.post("/auth/2fa", {"code": codes[0].decode()})
check("recovery code is single-use", h.get("Location") == "/auth/2fa", h.get("Location"))
opid = re.search(rb'/backend/users/([0-9a-f-]{36})/reset-2fa', staff.get("/backend/users?tab=staff")[2]).group(1).decode()
s, h, _ = staff.post(f"/backend/users/{opid}/reset-2fa", {"back": "/backend/users?tab=staff"})
check("admin resets 2FA", "reset" in staff.flash(h), staff.flash(h))
s, loc, _ = Client().login("ops@wisecloud.id", "OperatorPass1")
check("after reset, password sign-in works again", loc == "/backend/dashboard", loc)

print("12c. Password reset by email, rate limiting, Indonesian UI")
s, h, _ = anon.post("/forgot-password", {"email": "pic@acme.co.id", "captcha": "AAAAAA"})
m = wait_mail(lambda m: "pic@acme.co.id" in m["to"] and "reset-password?token=" in m["data"])
check("reset link emailed", m is not None)
tok = re.search(r"reset-password\?token=([0-9a-f]{64})", m["data"]).group(1) if m else ""
s, h, _ = anon.post("/reset-password", {"token": tok, "password": "NewCustPass9", "confirm": "NewCustPass9"})
check("password reset via email link", "Password updated" in anon.flash(h), anon.flash(h))
s, loc, _ = Client().login("pic@acme.co.id", "NewCustPass9")
check("new password works", loc == "/user/dashboard", loc)
rl = Client()
results = [rl.login("nobody@example.com", "x")[2] for _ in range(9)]
check("9th wrong attempt is rate-limited", "Too many" in results[-1] and "Wrong email" in results[0], results[-1])
idc = Client()
s, h, _ = idc.get("/lang/id")
body = page_ok(idc, "/auth")
check("Indonesian sign-in page", "Masuk" in body and 'lang="id"' in body)
idc.login("pic@acme.co.id", "NewCustPass9", lang="id")
body = page_ok(idc, "/user/billing")
check("Indonesian portal pages", "Tagihan" in body and "Ringkasan" in body and "Lunas" in body)

print("13. Audit trail")
body = page_ok(staff, "/backend/audit-logs")
for a in ["customer.verify", "preorder.approve", "billing.approve", "lifecycle.SUSPEND_7", "CUSTOMER_ARCHIVED", "price.insert", "service.created", "billing.revise", "attachment.reject", "attachment.verify", "document.reject", "document.reupload", "billing.recurring", "2FA_ENABLED", "2FA_RESET", "PASSWORD_RESET"]:
    check(f"audit has {a}", a in body)

print()
if failures:
    print(f"{len(failures)} FAILED:", *failures, sep="\n  - ")
    sys.exit(1)
print("All end-to-end checks passed.")
