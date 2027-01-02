// Kotak unggah kanvas (.rg-file) untuk semua input file, plus penolakan langsung format/ukuran yang salah.
// Aturan: foto PNG/JPG maks 2 MB, PDF maks 10 MB. Server memeriksa ulang dan mengompres.
(function () {
  if (window.wzFile) return; window.wzFile = true;
  function id() { return (document.documentElement.lang || "").indexOf("id") === 0 || document.documentElement.dataset.lang === "id"; }
  function T(en, ind) { return id() ? ind : en; }
  function size(n) { return n < 1048576 ? Math.ceil(n / 1024) + " KB" : (n / 1048576).toFixed(1).replace(".", id() ? "," : ".") + " MB"; }
  function problem(input, f) {
    var ext = (f.name.split(".").pop() || "").toLowerCase(), pdf = ext === "pdf", img = /^(png|jpe?g)$/.test(ext);
    var accept = (input.accept || "").toLowerCase().split(",").map(function (s) { return s.trim(); }).filter(function (s) { return s.charAt(0) === "."; });
    var allowed = accept.length ? accept : [".pdf", ".png", ".jpg", ".jpeg"];
    if (allowed.indexOf("." + ext) < 0 || !(pdf || img)) return f.name + ": " + T("only ", "hanya boleh ") + allowed.join(", ").toUpperCase().replace(/\./g, "");
    var max = pdf ? 10 : 2;
    if (f.size > max * 1048576) return f.name + " (" + size(f.size) + ") " + T("is too large. Maximum " + max + " MB.", "terlalu besar. Maksimal " + max + " MB.");
    return "";
  }
  function paint(input, error) {
    var box = input._wz; if (!box) return;
    var files = [].slice.call(input.files || []);
    box.querySelector(".wz-file__name").textContent = files.length ? files.map(function (f) { return f.name + ", " + size(f.size); }).join(", ") : T("No file selected", "Belum ada file");
    var st = box.querySelector(".wz-file__st");
    st.textContent = error || (files.length ? T("Ready to upload", "Siap diunggah") : "");
    st.hidden = !st.textContent;
    st.classList.toggle("is-error", !!error);
    box.querySelector(".wz-file__btn").textContent = files.length ? T("Change", "Ganti") : T("Choose File", "Pilih File");
  }
  function enhance(input) {
    if (input._wz || input.hidden || input.closest("[hidden]") && input.hasAttribute("data-native")) return;
    var box = document.createElement("span"); box.className = "wz-file";
    box.innerHTML = '<svg class="wz-icon" aria-hidden="true"><use href="/static/icons.svg#file-text"></use></svg><span class="wz-file__txt"><span class="wz-file__name"></span><span class="wz-file__st" role="status"></span></span><span class="wz-file__btn wz-btn wz-btn--outline wz-btn--sm" role="button"></span>';
    input._wz = box; input.classList.add("wz-file__input");
    input.parentNode.appendChild(box);
    box.addEventListener("click", function (e) { e.preventDefault(); input.click(); });
    if (input.form) input.form.addEventListener("reset", function () { setTimeout(function () { paint(input); }, 0); });
    paint(input);
  }
  // Capture: berjalan sebelum penangan halaman, jadi file yang ditolak tidak pernah diproses.
  document.addEventListener("change", function (e) {
    var input = e.target; if (!input || input.type !== "file") return;
    if (input.hasAttribute("data-shrink")) return; // halaman memperkecil sendiri sebelum mengirim
    var error = "";
    [].some.call(input.files || [], function (f) { return (error = problem(input, f)); });
    if (error) { input.value = ""; e.stopImmediatePropagation(); }
    paint(input, error);
  }, true);
  function scan() { document.querySelectorAll('input[type="file"]').forEach(enhance); }
  new MutationObserver(scan).observe(document.documentElement, { childList: true, subtree: true });
  scan();
})();

// Format isian: telepon +62 otomatis dengan strip, NIK/paspor maks 16, NPWP 16 digit (15 digit lama diberi 0 di depan).
(function () {
  if (window.wzFmt) return; window.wzFmt = true;
  function isPhone(i) { return i.tagName === "INPUT" && i.type !== "search" && (i.type === "tel" || /phone/i.test(i.name || "")); }
  function phone(raw, hasPrefix) {
    var d = raw.replace(/\D/g, ""), plus = raw.trim().charAt(0) === "+";
    if (plus && "62".indexOf(d) === 0) return "+" + d;          // sedang mengetik +62
    if (d.indexOf("62") === 0 && (plus || !hasPrefix)) d = d.slice(2);
    else if (plus) return "+" + d;                               // nomor luar negeri dibiarkan
    d = d.replace(/^0+/, "").slice(0, 13);
    if (!d) return "";
    var groups;
    if (d.charAt(0) === "8") groups = [d.slice(0, 3), d.slice(3, 7), d.slice(7)];
    else { var a = /^(2[124]|31|61)/.test(d) ? 2 : 3; groups = [d.slice(0, a), d.slice(a, a + 4), d.slice(a + 4)]; }
    var out = groups.filter(Boolean).join("-");
    return hasPrefix ? out : "+62 " + out;
  }
  function fix(i, done) {
    var n = (i.name || "") + " " + (i.dataset.kind || ""), v = i.value, out = v;
    if (isPhone(i)) { if (done || !/[-\s]$/.test(v)) out = phone(v, !!i.closest(".rg-phone")); }
    else if (/npwp/i.test(n) && i.type !== "file") { out = v.replace(/\D/g, "").slice(0, 16); if (done && out.length === 15) out = "0" + out; }
    else if (/ktp_number|\bnik\b/i.test(n)) out = v.replace(/[^0-9a-z]/gi, "").toUpperCase().slice(0, 16);
    if (out !== v) i.value = out;
    return out !== v;
  }
  document.addEventListener("input", function (e) {
    var i = e.target; if (!i || i.tagName !== "INPUT" || i.type === "file") return;
    if (e.inputType && e.inputType.indexOf("delete") === 0) return;
    fix(i);
  }, true);
  document.addEventListener("focusout", function (e) {
    var i = e.target; if (i && i.tagName === "INPUT" && i.type !== "file" && fix(i, true)) i.dispatchEvent(new Event("input", { bubbles: true }));
  }, true);
})();
