// Halaman auth (kanvas Wise Zone): tema, captcha, lihat kata sandi, toast, dan wizard registrasi 6 langkah.
document.documentElement.dataset.theme = document.documentElement.classList.contains("dark") ? "dark" : "light";
document.querySelectorAll("[data-theme-toggle]").forEach(function (b) { b.addEventListener("click", function () { var dark = !document.documentElement.classList.contains("dark"); document.documentElement.classList.toggle("dark", dark); var d = dark ? "dark" : "light"; try { localStorage.setItem("wc-theme", d); } catch (e) {} document.documentElement.dataset.theme = d; document.querySelector(".wz-auth-root").dataset.theme = d; }); });
document.querySelectorAll("[data-captcha-refresh]").forEach(function (b) { b.addEventListener("click", function () { var i = document.getElementById("captcha-img"); if (i) i.src = "/captcha.svg?" + Date.now(); }); });
document.querySelector(".wz-auth-root").dataset.theme = document.documentElement.dataset.theme;
document.querySelectorAll("[data-pw-eye]").forEach(function (b) { b.addEventListener("click", function () { var i = b.parentNode.querySelector("input"); i.type = i.type === "password" ? "text" : "password"; }); });
document.querySelectorAll("[data-toast-close]").forEach(function (b) { b.addEventListener("click", function () { b.parentNode.remove(); }); });
(function () {
  var f = document.querySelector("[data-wizard]"); if (!f) return;
  var steps = [].slice.call(f.querySelectorAll("[data-step]")), n = 0, bars = f.querySelectorAll(".rg-hst i");
  var cap = f.querySelector("[data-step-cap]"), prev = f.querySelector("[data-prev]"), next = f.querySelector("[data-next]"), sub = f.querySelector("[data-submit]");
  var L = f.dataset;
  function v(name) { var el = f.elements[name]; return el ? (el.value || "").trim() : ""; }
  function show(i) {
    n = i; steps.forEach(function (s, k) { s.hidden = k !== i; });
    [].forEach.call(bars, function (b, k) { b.classList.toggle("on", k <= i); });
    cap.innerHTML = ""; cap.append(L.stepWord + " " + (i + 1) + " " + L.of + " 6 · "); var bb = document.createElement("b"); bb.textContent = steps[i].dataset.name; cap.append(bb); if (i < 5) cap.append(" · " + L.nextWord + ": " + steps[i + 1].dataset.name);
    prev.style.visibility = i ? "visible" : "hidden"; next.hidden = i === 5; sub.hidden = i !== 5;
    if (i === 5) summary();
    window.scrollTo({ top: 0, behavior: "smooth" });
  }
  function valid(i) {
    var ok = true;
    steps[i].querySelectorAll("input,select,textarea").forEach(function (el) { if (ok && !el.disabled && !el.checkValidity()) { el.reportValidity(); ok = false; } });
    if (ok && i === 0 && v("password") !== v("confirm")) { var c = f.elements.confirm; c.setCustomValidity(L.mismatch); c.reportValidity(); c.setCustomValidity(""); ok = false; }
    return ok;
  }
  function summary() {
    var docs = [].slice.call(f.querySelectorAll("input[type=file]")).filter(function (x) { return x.files.length; }).length;
    var rows = [[steps[1].dataset.name, v("director_name") + " · " + v("director_position")], [steps[2].dataset.name, v("company_name") + " · NPWP " + v("npwp_number") + " · " + v("city")], [steps[3].dataset.name, v(f.elements.billing_same.checked ? "director_name" : "billing_name") + " · " + v(f.elements.billing_same.checked ? "director_email" : "billing_email")], [steps[4].dataset.name, docs + " " + L.files]];
    var box = f.querySelector("[data-summary]"); box.innerHTML = "";
    rows.forEach(function (r, k) { var d = document.createElement("div"); d.className = "rg-sum"; var h = document.createElement("div"); h.className = "h"; h.textContent = r[0]; var a = document.createElement("a"); a.href = "#"; a.textContent = L.change; a.onclick = function (e) { e.preventDefault(); show(k + 1); }; h.appendChild(a); var p = document.createElement("p"); p.textContent = r[1]; d.appendChild(h); d.appendChild(p); box.appendChild(d); });
  }
  next.addEventListener("click", function () { if (valid(n)) show(n + 1); });
  prev.addEventListener("click", function () { if (n) show(n - 1); });
  var amend = f.querySelector("[data-amend]");
  f.querySelector("[data-no-amend]").addEventListener("change", function () { var on = this.checked; amend.hidden = on; amend.querySelectorAll("input").forEach(function (x) { x.disabled = on; }); });
  var sec = f.querySelector('[data-step="4"]');
  function contacts() {
    sec.querySelectorAll("[data-same]").forEach(function (c) {
      var p = c.dataset.same, box = sec.querySelector('[data-contact="' + p + '"]'), note = sec.querySelector('[data-same-cap="' + p + '"]');
      box.hidden = c.checked; note.hidden = !c.checked;
      box.querySelectorAll("input").forEach(function (x) { x.disabled = c.checked; });
      var ph = v("director_phone");
      note.textContent = sec.dataset.uses + " " + [v("director_name"), v("director_position"), ph && "+62 " + ph, v("director_email")].filter(Boolean).join(" · ");
    });
  }
  sec.querySelectorAll("[data-same]").forEach(function (c) { c.addEventListener("change", contacts); });
  next.addEventListener("click", contacts);
  f.querySelector("[data-same-addr]").addEventListener("change", function () { if (!this.checked) return; f.elements.billing_address.value = [v("address"), v("city"), v("province"), v("postal_code")].filter(Boolean).join(", "); });
  show(0);
})();
(function () {
  var f = document.querySelector('form[action^="/register"]'); if (!f) return;
  var busy = false;
  function fail(msg) {
    document.querySelectorAll(".wz-auth-toast").forEach(function (x) { x.remove(); });
    var d = document.createElement("div"); d.className = "wz-toast wz-auth-toast error"; d.setAttribute("role", "alert"); d.textContent = msg;
    document.body.appendChild(d); setTimeout(function () { d.remove(); }, 7000);
    var i = document.getElementById("captcha-img"); if (i) i.src = "/captcha.svg?" + Date.now();
    var c = document.getElementById("captcha"); if (c) { c.value = ""; c.focus(); }
  }
  f.addEventListener("submit", function (e) {
    e.preventDefault();
    var bad = [].filter.call(f.querySelectorAll("input,select,textarea"), function (x) { return !x.disabled && !x.checkValidity(); })[0];
    if (bad) { bad.reportValidity(); return; }
    if (busy) return; busy = true;
    fetch(f.action, { method: "POST", body: new FormData(f), headers: { "x-wz-app": "1" }, credentials: "same-origin" }).then(function (r) {
      if ((r.headers.get("content-type") || "").indexOf("json") >= 0) return r.json().then(function (j) { busy = false; fail(j.message || "Error " + r.status); });
      return r.text().then(function (html) { if (!r.ok) { busy = false; fail("Error " + r.status); return; } document.open(); document.write(html); document.close(); });
    }).catch(function () { busy = false; fail(document.documentElement.lang === "id" ? "Tidak ada koneksi. Coba lagi." : "No connection. Try again."); });
  });
})();
// Toast hilang sendiri.
document.querySelectorAll(".wz-auth-toast").forEach(function (x) { setTimeout(function () { x.remove(); }, 7000); });
// Syarat & bar kekuatan kata sandi (registrasi & reset); aturannya sama dengan halaman Akun.
document.querySelectorAll("[data-pw-meter]").forEach(function (m) {
  var input = m.closest("form").querySelector('input[name="password"]'); if (!input) return;
  var bars = m.querySelectorAll(".pw-meter__bars i"), label = m.querySelector("[data-pw-label]");
  function paint() {
    var v = input.value, ok = { len: v.length >= 8, upper: /[A-Z]/.test(v), lower: /[a-z]/.test(v), num: /\d/.test(v), special: /[^A-Za-z0-9]/.test(v) };
    var score = Object.keys(ok).filter(function (k) { return ok[k]; }).length;
    m.hidden = !v;
    var tone = score <= 2 ? "var(--danger)" : score <= 4 ? "var(--warning)" : "var(--success)";
    bars.forEach(function (b, i) { b.style.background = Math.min(score, 4) > i ? tone : ""; });
    label.textContent = score <= 2 ? m.dataset.weak : score <= 4 && !ok.special ? m.dataset.ok : m.dataset.strong;
    m.querySelectorAll("[data-rule]").forEach(function (li) { li.classList.toggle("ok", ok[li.dataset.rule]); });
  }
  input.addEventListener("input", paint); paint();
});
// Petunjuk kolom tanggal kosong (iPhone): ikut isi kolom.
["input", "change"].forEach(function (ev) { document.addEventListener(ev, function (e) { var el = e.target; if (/^(date|time|datetime-local)$/.test(el.type)) el.toggleAttribute("data-empty", !el.value); }, true); });
