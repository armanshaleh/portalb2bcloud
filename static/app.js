// Wise Zone portal — progressive enhancement only; every page works without JavaScript.
// wzBoot runs once on load for the whole page and again for content swapped in by soft navigation (ROOT = <main>, again = true).
function wzBoot(ROOT, again) {
  "use strict";
  var $ = function (s, r) { return (r || ROOT).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || ROOT).querySelectorAll(s)); };
  var store = {
    get: function (k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
    set: function (k, v) { try { localStorage.setItem(k, v); } catch (e) { /* storage unavailable */ } }
  };

  // Active navigation item.
  var path = location.pathname;
  // Pages that live under another menu item.
  var navPath = path.indexOf("/backend/contracts") === 0 ? "/backend/docs" : path;
  $$(".nav a[href], .sheet-nav a.menu-item[href]").forEach(function (a) {
    var href = a.getAttribute("href");
    var q = href.indexOf("?");
    if (q > -1) {
      // Menu items that share a page and differ by ?tab= (Pelanggan / Akun Staf on /backend/users).
      var want = new URLSearchParams(href.slice(q + 1)), have = new URLSearchParams(location.search), ok = navPath === href.slice(0, q) || navPath.indexOf(href.slice(0, q) + "/") === 0;
      want.forEach(function (v, k) { if ((have.get(k) || (k === "tab" ? "staff" : "")) !== v) ok = false; });
      if ((navPath.indexOf("/backend/customers/") === 0 || navPath.indexOf("/backend/users") === 0) && want.get("tab") === (have.get("tab") || "customers")) ok = true;
      if (ok) a.classList.add("active");
      return;
    }
    if (href !== "/" && (navPath === href || navPath.indexOf(href + "/") === 0)) a.classList.add("active");
  });

  // Keep the menu where it was: remember its scroll position across page loads (desktop sidebar and mobile menu),
  // otherwise bring the active item into view.
  var session = {
    get: function (k) { try { return sessionStorage.getItem(k); } catch (e) { return null; } },
    set: function (k, v) { try { sessionStorage.setItem(k, v); } catch (e) { /* storage unavailable */ } }
  };
  var keepScroll = function (box, key, activeSel) {
    if (!box) return;
    var saved = parseInt(session.get(key) || "", 10);
    if (!isNaN(saved)) box.scrollTop = saved;
    var act = $(activeSel, box);
    if (act) {
      var b = box.getBoundingClientRect(), r = act.getBoundingClientRect();
      if (b.height > 0 && (r.top < b.top || r.bottom > b.bottom)) box.scrollTop += r.top - b.top - (b.height - r.height) / 2;
    }
    box.addEventListener("scroll", function () { session.set(key, String(box.scrollTop)); }, { passive: true });
  };
  keepScroll($(".sidebar .nav"), "wz-nav-scroll", "a.active");

  // Same-page links and GET forms (tabs, filters, search) keep the page where it was instead of jumping to the top.
  var keepKey = "wz-keep-scroll";
  try {
    var kept = JSON.parse(session.get(keepKey) || "null");
    session.set(keepKey, "");
    if (kept && kept.p === location.pathname && kept.y > 0) {
      if ("scrollRestoration" in history) history.scrollRestoration = "manual";
      window.scrollTo(0, kept.y);
      requestAnimationFrame(function () { window.scrollTo(0, kept.y); });
    }
  } catch (e) { /* ignore */ }
  var rememberScroll = function (url) {
    try {
      var u = new URL(url, location.href);
      if (u.origin === location.origin && u.pathname === location.pathname && !u.hash) {
        session.set(keepKey, JSON.stringify({ p: u.pathname, y: window.scrollY }));
      }
    } catch (e) { /* ignore */ }
  };
  document.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest("a[href]");
    if (!a || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || a.target || a.hasAttribute("download")) return;
    rememberScroll(a.href);
  });
  document.addEventListener("submit", function (e) {
    var f = e.target;
    if (f && (f.getAttribute("method") || "get").toLowerCase() === "get") rememberScroll(f.action || location.href);
  });

  // Theme toggle (light default).
  $$("[data-theme-toggle]").forEach(function (b) {
    b.addEventListener("click", function () {
      var dark = !document.documentElement.classList.contains("dark");
      document.documentElement.classList.toggle("dark", dark);
      store.set("wc-theme", dark ? "dark" : "light");
    });
  });

  // Sidebar collapse.
  if (store.get("wc-sidebar") === "collapsed") document.documentElement.classList.add("collapsed");
  requestAnimationFrame(function () { requestAnimationFrame(function () { document.documentElement.classList.remove("preload"); }); });
  $$("[data-collapse]").forEach(function (b) {
    b.addEventListener("click", function () {
      var c = document.documentElement.classList.toggle("collapsed");
      store.set("wc-sidebar", c ? "collapsed" : "expanded");
    });
  });

  // Dropdowns: one open at a time; close on outside click or Escape.
  document.addEventListener("click", function (e) {
    $$("details.dd[open]").forEach(function (d) { if (!d.contains(e.target)) d.removeAttribute("open"); });
  });
  $$("details.dd").forEach(function (d) {
    d.addEventListener("toggle", function () {
      if (d.open) $$("details.dd[open]").forEach(function (o) { if (o !== d) o.removeAttribute("open"); });
    });
  });
  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape") return;
    $$("details.dd[open]").forEach(function (d) { d.removeAttribute("open"); var s = $("summary", d); if (s) s.focus(); });
  });

  // Toasts.
  $$(".toast").forEach(function (t) {
    var close = function () { if (t.classList.contains("out")) return; t.classList.add("out"); setTimeout(function () { t.remove(); }, 190); };
    var b = $("button[data-close]", t) || $("button", t); if (b) b.addEventListener("click", close);
    setTimeout(close, t.classList.contains("has-undo") ? 10000 : (t.classList.contains("error") ? 5000 : 4000));
  });

  // Confirmation for destructive actions: an accessible <dialog> (Escape / Cancel keep the form unsent).
  var en = document.documentElement.lang === "en";
  // opts: { title, yes, code } — `code`: the user must type it before the red button works (heavy / permanent actions).
  var confirmDialog = function (message, danger, onOk, opts) {
    opts = opts || {};
    if (typeof HTMLDialogElement !== "function") {
      if (opts.code) { if (window.prompt(message + "\n\n" + (en ? "Type " : "Ketik ") + opts.code) === opts.code) onOk(opts.code); return; }
      if (window.confirm(message)) onOk(); return;
    }
    var d = document.createElement("dialog");
    d.className = "confirm";
    d.setAttribute("role", "alertdialog");
    d.setAttribute("aria-labelledby", "confirm-title");
    d.innerHTML = '<h2 id="confirm-title"></h2><p></p><label class="confirm-code" hidden><span></span><input class="wz-input" autocomplete="off" spellcheck="false"></label><div class="form-actions"><button type="button" class="btn outline" data-no></button><button type="button" class="btn" data-yes></button></div>';
    $("h2", d).textContent = opts.title || (en ? "Are you sure?" : "Anda yakin?");
    $("p", d).textContent = message;
    $("[data-no]", d).textContent = en ? "Cancel" : "Batal";
    var yes = $("[data-yes]", d);
    yes.textContent = opts.yes || (en ? "Continue" : "Lanjutkan");
    if (danger || opts.code) yes.classList.add("danger");
    var input = $(".confirm-code input", d);
    if (opts.code) {
      var lab = $(".confirm-code", d); lab.hidden = false;
      $(".confirm-code span", d).textContent = (en ? "Type " : "Ketik ") + opts.code + (en ? " to confirm" : " untuk konfirmasi");
      yes.disabled = true;
      input.addEventListener("input", function () { yes.disabled = input.value.trim() !== opts.code; });
      input.addEventListener("keydown", function (e) { if (e.key === "Enter" && !yes.disabled) { e.preventDefault(); yes.click(); } });
    }
    document.body.appendChild(d);
    var done = function () { d.close(); d.remove(); };
    $("[data-no]", d).addEventListener("click", done);
    d.addEventListener("cancel", function (e) { e.preventDefault(); done(); });
    yes.addEventListener("click", function () { if (yes.disabled) return; var v = input.value.trim(); done(); onOk(v); });
    d.showModal();
    (opts.code ? input : $("[data-no]", d)).focus();
  };
  var confirmOpts = function (el) {
    return { title: el.getAttribute("data-confirm-title") || "", yes: el.getAttribute("data-confirm-yes") || "", code: el.getAttribute("data-confirm-code") || "" };
  };
  // Dropdown saring / per halaman (kanvas): pilihan = tautan.
  $$("select[data-nav]").forEach(function (sel) {
    sel.addEventListener("change", function () { if (sel.value) location.href = sel.value; });
  });
  $$("form[data-confirm]").forEach(function (f) {
    f.addEventListener("submit", function (e) {
      if (f.dataset.confirmed) { delete f.dataset.confirmed; return; }
      e.preventDefault();
      e.stopImmediatePropagation();
      var danger = !!$("button.danger, button.danger-outline", f) || /delete|hapus|terminate|remove|archive|arsip/i.test(f.getAttribute("action") || "");
      confirmDialog(f.getAttribute("data-confirm"), danger, function (typed) {
        if (f.hasAttribute("data-confirm-code")) {
          var h = $("input[name=confirm]", f); if (!h) { h = document.createElement("input"); h.type = "hidden"; h.name = "confirm"; f.appendChild(h); }
          h.value = typed || "";
        }
        f.dataset.confirmed = "1";
        if (f.requestSubmit) f.requestSubmit(e.submitter || undefined); else f.submit();
      }, confirmOpts(f));
    });
  });

  // A single submit button can ask for confirmation too (forms with several actions).
  $$("button[data-confirm]").forEach(function (b) {
    b.addEventListener("click", function (e) {
      if (b.dataset.confirmed) { delete b.dataset.confirmed; return; }
      e.preventDefault();
      confirmDialog(b.getAttribute("data-confirm"), false, function () {
        b.dataset.confirmed = "1";
        var f = b.form; if (f && f.requestSubmit) f.requestSubmit(b); else b.click();
      }, confirmOpts(b));
    });
  });

  // Prevent double submits (uploads can take a moment).
  $$("form").forEach(function (f) {
    f.addEventListener("submit", function (e) {
      if (e.defaultPrevented) return;
      if (f.dataset.sent) { e.preventDefault(); return; }
      f.dataset.sent = "1";
      $$("button[type=submit], button:not([type])", f).forEach(function (b) { b.setAttribute("aria-busy", "true"); });
      setTimeout(function () { delete f.dataset.sent; }, 8000);
    });
  });

  // Uploads (the server re-checks everything): JPG/PNG/PDF only, photos shrunk in the browser to at most 3 MB
  // (2 MB for signatures), PDFs up to 10 MB (the server compresses them), at most data-max-files files.
  var MB = 1024 * 1024;
  var toBlob = function (c, type, q) { return new Promise(function (r) { c.toBlob(r, type, q); }); };
  var shrinkImage = function (file, maxBytes, keepPng) {
    if (!/^image\/(jpeg|png)$/.test(file.type) || !window.createImageBitmap) return Promise.resolve(file);
    if (file.size <= maxBytes) return Promise.resolve(file);
    return createImageBitmap(file).then(function (bmp) {
      var asPng = keepPng;
      var side = Math.min(2560, Math.max(bmp.width, bmp.height));
      var attempt = function (maxSide, q) {
        var scale = Math.min(1, maxSide / Math.max(bmp.width, bmp.height));
        var c = document.createElement("canvas");
        c.width = Math.max(1, Math.round(bmp.width * scale)); c.height = Math.max(1, Math.round(bmp.height * scale));
        var ctx = c.getContext("2d");
        if (!asPng) { ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, c.width, c.height); }
        ctx.drawImage(bmp, 0, 0, c.width, c.height);
        return toBlob(c, asPng ? "image/png" : "image/jpeg", q).then(function (blob) {
          if (blob && blob.size <= maxBytes) return blob;
          if (maxSide < 500) return blob;
          if (!asPng && q > 0.55) return attempt(maxSide, q - 0.1);
          return attempt(Math.round(maxSide * 0.8), asPng ? undefined : 0.8);
        });
      };
      return attempt(side, 0.85).then(function (blob) {
        bmp.close && bmp.close();
        if (!blob) return file;
        var base = file.name.replace(/\.[^.]+$/, "");
        return new File([blob], base + (asPng ? ".png" : ".jpg"), { type: asPng ? "image/png" : "image/jpeg" });
      });
    }).catch(function () { return file; });
  };
  $$("input[type=file]").forEach(function (inp) {
    inp.addEventListener("change", function () {
      var list = inp.files ? Array.prototype.slice.call(inp.files) : [];
      if (!list.length) return;
      var accept = (inp.getAttribute("accept") || ".jpg,.jpeg,.png,.pdf").toLowerCase();
      var allowJpg = /jpe?g/.test(accept);
      var maxFiles = parseInt(inp.getAttribute("data-max-files") || "0", 10);
      var maxImg = parseFloat(inp.getAttribute("data-max-image-mb") || "3") * MB;
      var fail = function (msg) { window.alert(msg); inp.value = ""; inp.dispatchEvent(new Event("change")); };
      if (maxFiles && list.length > maxFiles) return fail(L("Choose at most " + maxFiles + " files.", "Pilih maksimal " + maxFiles + " file."));
      var ext = new RegExp("\\.(" + accept.replace(/\./g, "").split(",").map(function (e) { return e.trim(); }).filter(Boolean).join("|") + ")$", "i");
      for (var k = 0; k < list.length; k++) {
        if (!ext.test(list[k].name)) return fail(L("This file type is not allowed here.", "Jenis file ini tidak diperbolehkan di sini."));
      }
      if (inp.dataset.busy) return;
      Promise.all(list.map(function (f) {
        if (/\.pdf$/i.test(f.name)) return Promise.resolve(f);
        return shrinkImage(f, maxImg, !allowJpg);
      })).then(function (out) {
        for (var k = 0; k < out.length; k++) {
          var pdf = /\.pdf$/i.test(out[k].name);
          if (pdf && out[k].size > 10 * MB) return fail(L("PDF files can be at most 10 MB.", "File PDF maksimal 10 MB."));
          if (!pdf && out[k].size > maxImg) return fail(L("This image is still too large after compression.", "Gambar ini masih terlalu besar setelah dikompres."));
        }
        var changed = out.some(function (f, k) { return f !== list[k]; });
        if (changed && window.DataTransfer) {
          var dt = new DataTransfer(); out.forEach(function (f) { dt.items.add(f); });
          inp.dataset.busy = "1"; inp.files = dt.files; inp.dispatchEvent(new Event("change")); delete inp.dataset.busy;
          var saved = list.reduce(function (a, f) { return a + f.size; }, 0) - out.reduce(function (a, f) { return a + f.size; }, 0);
          var host = inp.closest(".field") || inp.parentNode;
          var old = $(".compress-hint", host); if (old) old.remove();
          var hint = document.createElement("div"); hint.className = "hint compress-hint";
          hint.textContent = L("Photos compressed, ", "Foto dikompres, ") + Math.round(saved / 1024) + L(" KB smaller.", " KB lebih kecil.");
          host.appendChild(hint);
        }
      });
    });
  });

  // Captcha refresh.
  $$("[data-captcha-refresh]").forEach(function (b) {
    b.addEventListener("click", function () {
      var img = $("#captcha-img"); if (img) img.src = "/captcha.svg?r=" + Date.now();
    });
  });

  // Copy-to-clipboard buttons.
  $$("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var src = document.getElementById(b.getAttribute("data-copy"));
      if (!src) return;
      var text = src.value || src.textContent;
      if (navigator.clipboard) navigator.clipboard.writeText(text).then(function () { b.textContent = en ? "Copied" : "Tersalin"; });
      else { src.select && src.select(); document.execCommand("copy"); b.textContent = en ? "Copied" : "Tersalin"; }
    });
  });
  $$("[data-reveal]").forEach(function (b) {
    b.addEventListener("click", function () {
      var i = document.getElementById(b.getAttribute("data-reveal"));
      if (i) i.type = i.type === "password" ? "text" : "password";
    });
  });

  // Auto refresh (network status pages).
  var r = !again && document.body.getAttribute("data-refresh");
  if (r) setInterval(function () { if (!document.hidden) location.reload(); }, parseInt(r, 10) * 1000);

  // Ticket form: show the fields of the chosen category.
  var cat = $("#ticket-category");
  if (cat) {
    var sync = function () {
      $$("[data-cat]").forEach(function (g) {
        var on = g.getAttribute("data-cat") === cat.value;
        g.hidden = !on;
        $$("input,textarea", g).forEach(function (i) { i.disabled = !on; i.required = on && i.type !== "file"; });
      });
      var gf = $("#goods-out-file"); if (gf) { gf.hidden = cat.value !== "GOODS_OUT"; $("input", gf).required = cat.value === "GOODS_OUT"; }
    };
    cat.addEventListener("change", sync); sync();
  }

  // Billing document builder: add/remove lines and live Coretax totals (server recomputes).
  var lines = $("#lines");
  if (lines) {
    var types = {};
    try { types = JSON.parse($("#customer-types").textContent); } catch (e) { /* ignore */ }
    // Customer type from the selected option's data-ctype (customers and prospects), else the JSON map.
    var ctypeOf = function () {
      var el = $("#customer"); if (!el) return "";
      var o = el.options ? el.options[el.selectedIndex] : null;
      return (o && o.getAttribute("data-ctype")) || types[el.value] || "";
    };
    var fmt = function (n) { return "Rp " + Math.round(n).toString().replace(/\B(?=(\d{3})+(?!\d))/g, "."); };
    var money = function (s) { var d = String(s || "").replace(/[^0-9]/g, ""); return d ? parseInt(d, 10) : 0; };
    var recalc = function () {
      var sub = 0;
      $$(".line", lines).forEach(function (row) {
        var q = parseFloat(($("[name=qty]", row).value || "0").replace(",", ".")) || 0;
        sub += Math.round(q * money($("[name=price]", row).value));
      });
      var lineSel = $("[name=service_line]");
      var docType = $("[name=doc_type]");
      // KSO quotation (Wise Network): no DPP/PPN. The server decides from the catalogue category; this is a preview.
      var kso = lineSel && lineSel.value === "NETWORK" && (!docType || docType.value === "QUO") &&
        $$("[name=desc]", lines).some(function (i) { return /\bkso\b|kerja sama operasi/i.test(i.value); });
      var ent = ctypeOf() === "ENT" && !kso;
      var dpp = ent ? Math.round(sub * 11 / 12) : sub;
      var vat = ent ? Math.round(dpp * 0.12) : 0;
      $("#t-sub").textContent = fmt(sub);
      $("#t-vat").textContent = fmt(vat);
      $("#t-vat-row").hidden = !ent;
      $("#t-total").textContent = fmt(sub + vat);
    };
    var tpl = $(".line", lines).cloneNode(true);
    $("#add-line").addEventListener("click", function () {
      var n = tpl.cloneNode(true);
      $$("input", n).forEach(function (i) { i.value = i.name === "qty" ? "1" : (i.name === "unit" ? "pcs" : ""); });
      lines.appendChild(n);
      if (window.wzSelect) $$("select", n).forEach(window.wzSelect);
      recalc();
    });
    lines.addEventListener("click", function (e) {
      if (e.target.closest("[data-remove]") && $$(".line", lines).length > 1) { e.target.closest(".line").remove(); recalc(); }
    });
    lines.addEventListener("input", recalc);
    $("#customer").addEventListener("change", recalc);
    ["service_line", "doc_type"].forEach(function (n) { var el = $("select[name=" + n + "]"); if (el) el.addEventListener("change", recalc); });
    // Catalogue picker: fills the first empty line (or a new one); a setup fee becomes an extra OTC line.
    var catalog = $("[data-catalog]");
    var setLine = function (row, kind, desc, price) {
      var k = $("select[name=kind]", row); if (k) { k.value = kind; k.dispatchEvent(new Event("change")); }
      $("[name=desc]", row).value = desc; $("[name=qty]", row).value = "1";
      $("[name=price]", row).value = String(price).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
    };
    var freeLine = function () {
      var empty = $$(".line", lines).filter(function (r) { return !$("[name=desc]", r).value.trim() && !$("[name=price]", r).value.trim(); })[0];
      if (empty) return empty;
      $("#add-line").click();
      var all = $$(".line", lines); return all[all.length - 1];
    };
    if (catalog) catalog.addEventListener("change", function () {
      var o = catalog.options[catalog.selectedIndex];
      if (!o || !o.value) return;
      setLine(freeLine(), o.getAttribute("data-kind"), o.getAttribute("data-name"), o.getAttribute("data-price"));
      var setup = parseInt(o.getAttribute("data-setup") || "0", 10);
      if (setup > 0) setLine(freeLine(), "OTC", "Setup / instalasi — " + o.getAttribute("data-name"), setup);
      var sl = $("select[name=service_line]");
      if (sl && !sl.dataset.touched) { sl.value = o.getAttribute("data-line"); sl.dispatchEvent(new Event("change")); }
      catalog.value = ""; catalog.dispatchEvent(new Event("change"));
      recalc();
    });
    var slSel = $("select[name=service_line]");
    if (slSel) slSel.addEventListener("input", function () { slSel.dataset.touched = "1"; });
    recalc();
  }

  // Purchase order lines: add/remove rows (totals are computed on the server).
  var poLines = $("#po-lines");
  if (poLines) {
    var poTpl = $(".line", poLines).cloneNode(true);
    $("#po-add-line").addEventListener("click", function () {
      var n = poTpl.cloneNode(true);
      $$("input", n).forEach(function (i) { i.value = i.name === "qty" ? "1" : (i.name === "unit" ? "pcs" : ""); });
      poLines.appendChild(n);
      if (window.wzSelect) $$("select", n).forEach(window.wzSelect);
    });
    poLines.addEventListener("click", function (e) {
      if (e.target.closest("[data-remove]") && $$(".line", poLines).length > 1) e.target.closest(".line").remove();
    });
  }

  // Customer filter in monitor access lists.
  var filter = $("#customer-filter");
  if (filter) filter.addEventListener("input", function () {
    var q = filter.value.toLowerCase();
    $$("[data-customer]").forEach(function (el) { el.hidden = el.getAttribute("data-customer").toLowerCase().indexOf(q) < 0; });
  });

  // Contract viewer: discourage casual copying (watermark is the real control).
  var v = $(".viewer");
  if (v) v.addEventListener("contextmenu", function (e) { e.preventDefault(); });


  // Custom select: the native <select> stays in the form (value, required, no-JS fallback); a button + listbox
  // replaces the platform popup so it always opens right below the field and looks the same everywhere.
  (function () {
    var openState = null;
    var closeList = function (focusBtn) {
      if (!openState) return;
      var st = openState; openState = null;
      st.list.remove();
      st.btn.setAttribute("aria-expanded", "false");
      if (focusBtn) st.btn.focus();
    };
    var place = function (st) {
      var r = st.btn.getBoundingClientRect();
      var list = st.list;
      list.style.width = r.width + "px";
      list.style.left = Math.max(8, Math.min(r.left, window.innerWidth - r.width - 8)) + "px";
      var below = window.innerHeight - r.bottom - 8, above = r.top - 8;
      var h = Math.min(list.scrollHeight, 320);
      if (below < Math.min(h, 220) && above > below) {
        list.style.top = ""; list.style.bottom = (window.innerHeight - r.top + 4) + "px";
        list.style.maxHeight = Math.min(320, above - 4) + "px";
      } else {
        list.style.bottom = ""; list.style.top = (r.bottom + 4) + "px";
        list.style.maxHeight = Math.min(320, below - 4) + "px";
      }
    };
    window.addEventListener("resize", function () { closeList(false); });
    document.addEventListener("scroll", function (e) { if (openState && !openState.list.contains(e.target)) place(openState); }, true);
    document.addEventListener("mousedown", function (e) {
      if (openState && !openState.list.contains(e.target) && !openState.btn.contains(e.target)) closeList(false);
    });

    var uid = 0;
    var enhance = function (sel) {
      if (sel.multiple || sel.hasAttribute("data-native") || sel.classList.contains("wz-input") || sel.dataset.enhanced) return;
      sel.dataset.enhanced = "1";
      var wrap = document.createElement("div");
      wrap.className = "sel";
      sel.parentNode.insertBefore(wrap, sel);
      wrap.appendChild(sel);
      sel.tabIndex = -1;
      sel.setAttribute("aria-hidden", "true");
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "sel-btn";
      btn.setAttribute("aria-haspopup", "listbox");
      btn.setAttribute("aria-expanded", "false");
      var label = sel.id ? $('label[for="' + sel.id + '"]') : null;
      if (!label) { var f = sel.closest(".field, div"); label = f ? $("label", f) : null; }
      if (label) btn.setAttribute("aria-label", label.textContent.trim());
      var txt = document.createElement("span"); txt.className = "sel-text";
      btn.appendChild(txt);
      wrap.appendChild(btn);
      var sync = function () {
        var o = sel.options[sel.selectedIndex];
        txt.textContent = o ? o.textContent : "";
        btn.classList.toggle("placeholder", !!o && o.value === "");
        btn.disabled = sel.disabled;
      };
      sync();
      sel.addEventListener("change", sync);
      new MutationObserver(sync).observe(sel, { attributes: true, attributeFilter: ["disabled"] });
      sel.addEventListener("invalid", function () { btn.classList.add("invalid"); btn.focus(); });

      var open = function () {
        if (sel.disabled) return;
        closeList(false);
        var list = document.createElement("div");
        list.className = "sel-list";
        list.setAttribute("role", "listbox");
        list.id = "sel-list-" + (++uid);
        if (btn.getAttribute("aria-label")) list.setAttribute("aria-label", btn.getAttribute("aria-label"));
        var search = null;
        if (sel.options.length > 8) {
          search = document.createElement("input");
          search.type = "search"; search.className = "sel-search";
          search.placeholder = en ? "Search…" : "Cari…";
          search.setAttribute("aria-label", search.placeholder);
          list.appendChild(search);
        }
        var opts = [], heads = [], group = null;
        Array.prototype.forEach.call(sel.options, function (o, i) {
          // <optgroup> → a non-selectable heading above its options.
          var g = o.parentNode && o.parentNode.tagName === "OPTGROUP" ? o.parentNode : null;
          if (g && g !== group) {
            var hd = document.createElement("div");
            hd.className = "sel-group"; hd.setAttribute("role", "presentation"); hd.textContent = g.label;
            list.appendChild(hd); heads.push(hd);
          }
          group = g;
          var d = document.createElement("div");
          d.className = "sel-opt"; d.setAttribute("role", "option"); d.id = list.id + "-" + i;
          d.textContent = o.textContent;
          if (o.disabled) d.setAttribute("aria-disabled", "true");
          if (sel.required && o.value === "") d.hidden = true;
          if (i === sel.selectedIndex) d.setAttribute("aria-selected", "true");
          d.dataset.index = i;
          list.appendChild(d); opts.push(d);
        });
        document.body.appendChild(list);
        var st = { btn: btn, list: list, sel: sel, opts: opts, active: Math.max(0, sel.selectedIndex) };
        openState = st;
        btn.setAttribute("aria-expanded", "true");
        btn.setAttribute("aria-controls", list.id);
        var visible = function () { return opts.filter(function (o) { return !o.hidden && o.getAttribute("aria-disabled") !== "true"; }); };
        var setActive = function (el) {
          opts.forEach(function (o) { o.classList.remove("active"); });
          if (!el) return;
          el.classList.add("active"); st.active = +el.dataset.index;
          btn.setAttribute("aria-activedescendant", el.id);
          var top = el.offsetTop, bottom = top + el.offsetHeight;
          if (top < list.scrollTop + (search ? search.offsetHeight + 8 : 0)) list.scrollTop = top - (search ? search.offsetHeight + 8 : 4);
          else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight + 4;
        };
        var choose = function (el) {
          if (!el || el.getAttribute("aria-disabled") === "true") return;
          var i = +el.dataset.index;
          if (sel.selectedIndex !== i) { sel.selectedIndex = i; sel.dispatchEvent(new Event("change", { bubbles: true })); }
          btn.classList.remove("invalid");
          sync(); closeList(true);
        };
        st.move = function (dir) {
          var v = visible(); if (!v.length) return;
          var cur = v.indexOf(opts[st.active]);
          setActive(v[Math.max(0, Math.min(v.length - 1, cur < 0 ? 0 : cur + dir))]);
        };
        st.chooseActive = function () { choose(opts[st.active]); };
        st.setActive = setActive;
        list.addEventListener("mousemove", function (e) { var o = e.target.closest(".sel-opt"); if (o && !o.classList.contains("active") && o.getAttribute("aria-disabled") !== "true") setActive(o); });
        list.addEventListener("click", function (e) { var o = e.target.closest(".sel-opt"); if (o) choose(o); });
        place(st);
        setActive(opts[st.active]);
        if (search) {
          search.addEventListener("input", function () {
            var q = search.value.toLowerCase();
            opts.forEach(function (o) { o.hidden = q && o.textContent.toLowerCase().indexOf(q) < 0; });
            heads.forEach(function (hd) { hd.hidden = !!q; });
            setActive(visible()[0] || null);
          });
          search.addEventListener("keydown", function (e) { keys(e); });
          search.focus();
        }
      };
      var typed = "", typedAt = 0;
      var keys = function (e) {
        var st = openState && openState.btn === btn ? openState : null;
        if (!st) {
          if (["ArrowDown", "ArrowUp", "Enter", " "].indexOf(e.key) >= 0) { e.preventDefault(); open(); }
          return;
        }
        if (e.key === "ArrowDown") { e.preventDefault(); st.move(1); }
        else if (e.key === "ArrowUp") { e.preventDefault(); st.move(-1); }
        else if (e.key === "Home") { e.preventDefault(); st.move(-1e6); }
        else if (e.key === "End") { e.preventDefault(); st.move(1e6); }
        else if (e.key === "Enter") { e.preventDefault(); st.chooseActive(); }
        else if (e.key === "Escape") { e.preventDefault(); closeList(true); }
        else if (e.key === "Tab") { closeList(false); }
        else if (e.key === " " && e.target === btn) { e.preventDefault(); st.chooseActive(); }
        else if (e.key.length === 1 && e.target === btn) {
          var now = Date.now(); typed = (now - typedAt > 700 ? "" : typed) + e.key.toLowerCase(); typedAt = now;
          var hit = st.opts.filter(function (o) { return o.textContent.trim().toLowerCase().indexOf(typed) === 0; })[0];
          if (hit) st.setActive(hit);
        }
      };
      btn.addEventListener("click", function () { if (openState && openState.btn === btn) closeList(true); else open(); });
      btn.addEventListener("keydown", keys);
    };
    window.wzSelect = enhance;
    $$("select").forEach(enhance);
  })();

  // Print buttons.
  $$("[data-print]").forEach(function (b) { b.addEventListener("click", function () { window.print(); }); });

  var useEl = $("svg use");
  var sprite = useEl ? (useEl.getAttribute("href") || "").split("#")[0] : "/static/icons.svg";
  var iconSvg = function (name) { return '<svg class="i" aria-hidden="true" focusable="false"><use href="' + sprite + "#" + name + '"></use></svg>'; };
  var lang = document.documentElement.lang || "en";
  var L = function (en, id) { return lang === "id" ? id : en; };

  // Errors appear inside the form that caused them, right above its button; they fade after 5 s or once the user types.
  var lastKey = "wz-last-form";
  document.addEventListener("submit", function (e) {
    var f = e.target;
    if (!f || (f.getAttribute("method") || "get").toLowerCase() !== "post") return;
    var action = f.getAttribute("action") || "";
    var same = $$("form").filter(function (x) { return (x.getAttribute("action") || "") === action; });
    session.set(lastKey, JSON.stringify({ p: location.pathname, a: action, i: same.indexOf(f) }));
  });
  (function () {
    var info = null;
    try { info = JSON.parse(session.get(lastKey) || "null"); } catch (e) { info = null; }
    session.set(lastKey, "");
    var toast = $(".toast.error");
    if (!toast || !info || info.p !== location.pathname) return;
    var forms = $$("form").filter(function (x) { return (x.getAttribute("action") || "") === info.a; });
    var form = forms[info.i] || forms[0];
    if (!form || form.offsetParent === null) return;
    var box = document.createElement("div");
    box.className = "form-error"; box.setAttribute("role", "alert");
    box.textContent = ($(".msg-text", toast) || toast).textContent.replace(/×$/, "").trim();
    var btns = $$("button[type=submit], button:not([type])", form);
    var btn = btns[btns.length - 1];
    var anchor = btn ? (btn.closest(".form-row") || btn.closest("p") || btn) : null;
    if (anchor && form.contains(anchor)) anchor.parentNode.insertBefore(box, anchor); else form.appendChild(box);
    toast.remove();
    box.scrollIntoView({ block: "center" });
    var gone = false;
    var hide = function () {
      if (gone) return; gone = true;
      box.style.transition = "opacity .25s"; box.style.opacity = "0";
      setTimeout(function () { box.remove(); }, 260);
    };
    setTimeout(hide, 5000);
    form.addEventListener("input", hide, { once: true });
  })();

  // Money fields: "Rp" prefix and thousands dots while typing (the server accepts the dotted form).
  var moneyName = /(^|_)(price|fee|amount|total|monthly|cost|dp|otc|budget|paid)$/;
  var moneyLabel = /\b(IDR|Rp)\b/;
  var labelOf = function (i) {
    var l = (i.id && $('label[for="' + i.id + '"]')) || (i.closest(".field, div") && $("label", i.closest(".field, div")));
    return l ? l.textContent : "";
  };
  var moneyFmt = function (i) {
    var digits = i.value.replace(/\D/g, "").replace(/^0+(?=\d)/, "");
    var before = i.value.slice(0, i.selectionStart || 0).replace(/\D/g, "").length;
    var out = digits.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
    i.value = out;
    if (document.activeElement === i) {
      var pos = 0, seen = 0;
      while (pos < out.length && seen < before) { if (/\d/.test(out[pos])) seen++; pos++; }
      try { i.setSelectionRange(pos, pos); } catch (e) { /* ignore */ }
    }
  };
  var moneyInit = function (i) {
    var t = (i.getAttribute("type") || "text").toLowerCase();
    if (i.hasAttribute("data-no-money") || t !== "text") return;
    if (!(i.hasAttribute("data-money") || moneyName.test(i.name || "") || moneyLabel.test(labelOf(i)))) return;
    if (!i.closest(".money")) {
      var wrap = document.createElement("span"); wrap.className = "money";
      i.parentNode.insertBefore(wrap, i); wrap.appendChild(i);
      var rp = document.createElement("span"); rp.className = "rp"; rp.textContent = "Rp"; wrap.insertBefore(rp, i);
    }
    i.setAttribute("inputmode", "numeric"); i.setAttribute("autocomplete", "off"); i.dataset.moneyOn = "1";
    if (i.value) moneyFmt(i);
  };
  $$("input").forEach(moneyInit);
  // Rows added later (billing and PO lines) get the same treatment.
  document.addEventListener("input", function (e) { var i = e.target; if (i && i.dataset && i.dataset.moneyOn) moneyFmt(i); });
  if (!again && window.MutationObserver) new MutationObserver(function (muts) {
    muts.forEach(function (m) { m.addedNodes.forEach(function (n) {
      if (n.nodeType !== 1) return;
      (n.matches("input") ? [n] : $$("input", n)).forEach(function (i) { if (!i.dataset.moneyOn) moneyInit(i); else if (!i.closest(".money")) { delete i.dataset.moneyOn; moneyInit(i); } });
    }); });
  }).observe(document.body, { childList: true, subtree: true });

  // Password fields: tap the eye for a quick glance, hold it to keep looking; new passwords get a live checklist once typing starts.
  $$("input[type=password]").forEach(function (i) {
    var wrap = document.createElement("span"); wrap.className = "pw-wrap";
    i.parentNode.insertBefore(wrap, i); wrap.appendChild(i);
    var b = document.createElement("button");
    b.type = "button"; b.className = "pw-peek"; b.setAttribute("aria-label", L("Show password", "Lihat password")); b.innerHTML = iconSvg("eye");
    wrap.appendChild(b);
    // Tap: a quick glance (about 1 s). Press and hold: visible while held, hidden on release.
    var timer = null, holdTimer = null, held = false;
    var show = function () { clearTimeout(timer); i.type = "text"; };
    var hide = function () { clearTimeout(timer); i.type = "password"; };
    b.addEventListener("pointerdown", function (e) {
      e.preventDefault(); held = false; show();
      holdTimer = setTimeout(function () { held = true; }, 350);
      try { b.setPointerCapture(e.pointerId); } catch (x) { /* ignore */ }
    });
    var release = function () {
      clearTimeout(holdTimer);
      if (held) hide(); else timer = setTimeout(hide, 1000);
      held = false;
    };
    b.addEventListener("pointerup", release);
    b.addEventListener("pointercancel", release);
    b.addEventListener("contextmenu", function (e) { e.preventDefault(); });
    b.addEventListener("keydown", function (e) { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); show(); timer = setTimeout(hide, 1000); } });
    if (i.form) i.form.addEventListener("submit", function () { i.type = "password"; });
    if ((i.getAttribute("autocomplete") || "") !== "new-password" || i.name === "confirm") return;
    var rules = [
      ["len", L("8+ characters", "8+ karakter"), function (v) { return v.length >= 8; }],
      ["up", L("Uppercase", "Huruf besar"), function (v) { return /[A-Z]/.test(v); }],
      ["low", L("Lowercase", "Huruf kecil"), function (v) { return /[a-z]/.test(v); }],
      ["num", L("Number", "Angka"), function (v) { return /\d/.test(v); }],
      ["sym", L("Symbol (recommended)", "Simbol (dianjurkan)"), function (v) { return /[^A-Za-z0-9]/.test(v); }]
    ];
    var ul = document.createElement("ul"); ul.className = "pw-rules";
    rules.forEach(function (r) { var li = document.createElement("li"); li.textContent = r[1]; li.dataset.rule = r[0]; ul.appendChild(li); });
    var meter = document.createElement("div"); meter.className = "pw-strength";
    wrap.parentNode.insertBefore(ul, wrap.nextSibling);
    ul.parentNode.insertBefore(meter, ul.nextSibling);
    ul.hidden = true; meter.hidden = true;
    var check = function () {
      var v = i.value, req = 0;
      ul.hidden = !v; meter.hidden = !v;
      rules.forEach(function (r, k) { var ok = r[2](v); $("[data-rule=" + r[0] + "]", ul).classList.toggle("ok", ok); if (ok && k < 4) req++; });
      var sym = rules[4][2](v);
      if (!v) { meter.textContent = ""; meter.className = "pw-strength"; i.setCustomValidity(""); return; }
      var level = req < 4 ? "weak" : (sym || v.length >= 12 ? "strong" : "fair");
      meter.className = "pw-strength " + level;
      meter.textContent = { weak: L("Weak", "Lemah"), fair: L("Fair", "Cukup"), strong: L("Strong", "Kuat") }[level];
      i.setCustomValidity(req < 4 ? L("Use 8+ characters with uppercase, lowercase and a number.", "Gunakan 8+ karakter dengan huruf besar, huruf kecil dan angka.") : "");
    };
    i.addEventListener("input", check); check();
  });

  // File pickers: one consistent control that shows what was chosen.
  $$("input[type=file]").forEach(function (i) {
    if (i.closest(".file-pick")) return;
    var label = document.createElement("label"); label.className = "file-pick";
    i.parentNode.insertBefore(label, i); label.appendChild(i);
    var btn = document.createElement("span"); btn.className = "fp-btn"; btn.innerHTML = iconSvg("upload") + (i.multiple ? L("Choose Files", "Pilih File") : L("Choose File", "Pilih File"));
    var name = document.createElement("span"); name.className = "fp-name"; name.textContent = L("No file chosen", "Belum ada file");
    label.appendChild(btn); label.appendChild(name);
    i.addEventListener("change", function () {
      var n = i.files ? i.files.length : 0;
      label.classList.toggle("has-file", n > 0);
      name.textContent = n === 0 ? L("No file chosen", "Belum ada file") : n === 1 ? i.files[0].name : n + " " + L("files", "file");
    });
  });

  // Phones and tablets: an "Add …" form that sits below its list folds away; its button goes into the list's heading
  // (data-collapse-mobile="#heading"), so there is no lone button above the list. Errors keep the form open.
  if (window.matchMedia && window.matchMedia("(max-width: 1000px)").matches) {
    $$(".card[data-collapse-mobile]").forEach(function (card) {
      var h = $("h2", card); if (!h) return;
      var sel = card.getAttribute("data-collapse-mobile");
      var head = sel ? document.querySelector(sel) : null;
      var btn = document.createElement("button");
      btn.type = "button"; btn.className = "btn sm"; btn.innerHTML = iconSvg("plus") + h.textContent.trim();
      btn.setAttribute("aria-expanded", "false");
      if (!card.id) card.id = "fold-" + Math.random().toString(36).slice(2, 8);
      btn.setAttribute("aria-controls", card.id);
      var open = !!$(".form-error", card);
      if (head) {
        head.classList.add("list-head");
        head.appendChild(btn);
        var listCard = head.closest(".card") || head;
        listCard.parentNode.insertBefore(card, listCard);
        if (card.parentNode.classList.contains("grid")) card.style.gridColumn = "1 / -1";
      } else {
        var content = $("main.content") || card.parentNode;
        var wrap = document.createElement("div"); wrap.className = "list-head list-head-bare fold-only";
        wrap.appendChild(btn);
        var tb = $(".toolbar", content);
        content.insertBefore(wrap, tb && tb.parentNode === content ? tb.nextSibling : content.firstChild);
        wrap.parentNode.insertBefore(card, wrap.nextSibling);
      }
      card.hidden = !open; btn.setAttribute("aria-expanded", String(open));
      btn.addEventListener("click", function () {
        card.hidden = !card.hidden;
        btn.setAttribute("aria-expanded", String(!card.hidden));
        if (!card.hidden) { card.classList.remove("reveal-in"); void card.offsetWidth; card.classList.add("reveal-in"); var f = $("input:not([type=hidden]),select,textarea", card); if (f) f.focus({ preventScroll: true }); card.scrollIntoView({ block: "nearest", behavior: "smooth" }); }
      });
    });
  }
  // Forms hidden behind a button open by themselves when the server sent back an error.
  $$("[hidden]").forEach(function (el) { if (el.classList.contains("card") && $(".form-error", el)) el.hidden = false; });

  // Sheets (mobile): one open at a time, above the bottom bar; backdrop, Escape and the close button dismiss them.
  var backdrop = $(".sheet-backdrop");
  var openSheet = null;
  var closeSheet = function () {
    if (!openSheet) return;
    openSheet.hidden = true;
    $$('[data-sheet="' + openSheet.id + '"]').forEach(function (b) { b.setAttribute("aria-expanded", "false"); });
    openSheet = null;
    if (backdrop) backdrop.hidden = true;
  };
  var showSheet = function (sheet) {
    if (openSheet === sheet) { closeSheet(); return; }
    closeSheet();
    openSheet = sheet; sheet.hidden = false;
    $$('[data-sheet="' + sheet.id + '"]').forEach(function (b) { b.setAttribute("aria-expanded", "true"); });
    if (backdrop) backdrop.hidden = false;
    if (sheet.id === "sheet-menu" && !sheet.dataset.kept) { sheet.dataset.kept = "1"; keepScroll($(".sheet-body", sheet), "wz-mnav-scroll", "a.active"); }
  };
  document.addEventListener("click", function (e) {
    var t = e.target.closest && e.target.closest("[data-sheet]");
    if (t) { var sh = document.getElementById(t.getAttribute("data-sheet")); if (sh) showSheet(sh); return; }
    if (e.target.closest && e.target.closest("[data-sheet-close]")) closeSheet();
  });
  if (backdrop) backdrop.addEventListener("click", closeSheet);
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") closeSheet(); });

  var phone = window.matchMedia && window.matchMedia("(max-width: 640px)").matches;
  var mobile = window.matchMedia && window.matchMedia("(max-width: 900px)").matches;

  // Phones: secondary toolbar buttons move into a "⋯" sheet; the main action stays on the right.
  if (phone) {
    var nMore = 0;
    $$(".toolbar .group").forEach(function (g) {
      var items = Array.prototype.slice.call(g.children).filter(function (el) {
        var b = el.matches(".btn") ? el : $(".btn", el);
        return b && b.classList.contains("outline") && !el.matches("input, select") && !$("input:not([type=hidden]), select", el);
      });
      if (items.length < 2) return;
      var id = "sheet-more-" + (++nMore);
      var trigger = document.createElement("button");
      trigger.type = "button"; trigger.className = "btn outline sm"; trigger.textContent = "⋯";
      trigger.setAttribute("aria-label", L("More actions", "Aksi lain")); trigger.setAttribute("data-sheet", id);
      trigger.setAttribute("aria-expanded", "false"); trigger.setAttribute("aria-controls", id);
      g.insertBefore(trigger, items[0]);
      var sheet = document.createElement("div");
      sheet.className = "sheet lglass sheet-more"; sheet.id = id; sheet.hidden = true;
      sheet.setAttribute("role", "dialog"); sheet.setAttribute("aria-modal", "true");
      sheet.innerHTML = '<div class="sheet-head"><strong></strong><button type="button" class="icon-btn" data-sheet-close>' + iconSvg("x") + '</button></div><div class="sheet-body"></div>';
      $(".sheet-head strong", sheet).textContent = L("More Actions", "Aksi Lain");
      $("[data-sheet-close]", sheet).setAttribute("aria-label", L("Close", "Tutup"));
      var body = $(".sheet-body", sheet);
      items.forEach(function (el) { body.appendChild(el); });
      document.body.appendChild(sheet);
    });
  }

  // Detail pages: the toolbar's "← Back", status bubbles and PDF/Print move into the header (status next to the title,
  // PDF/Print as icon buttons), so no thin card is left holding them. A title like "TCK-1 · Subject" shows the code small.
  if (!again) (function () {
    var bar = document.querySelector(".topbar .bar");
    var tw = bar && bar.querySelector(".title-wrap");
    var h1 = tw && tw.querySelector("h1");
    if (!bar || !tw || !h1) return;
    var txt = h1.textContent.trim(), cut = txt.indexOf(" · ");
    if (cut > 0 && /\d/.test(txt.slice(0, cut)) && txt.slice(0, cut).indexOf(" ") < 0) {
      var code = txt.slice(0, cut);
      h1.textContent = txt.slice(cut + 3);
      var tc = document.createElement("div"); tc.className = "title-code"; tc.textContent = code;
      tw.insertBefore(tc, h1);
      var sub = tw.querySelector(".sub");
      if (sub) sub.textContent = code + " · " + sub.textContent; else { sub = document.createElement("div"); sub.className = "sub"; sub.textContent = code; tw.appendChild(sub); }
      h1.title = txt;
    }
    var backUse = $('main.content > .toolbar:first-child a.btn.ghost use[href$="#arrow-left"]');
    var backA = backUse && backUse.closest("a");
    if (!backA) return;
    var tb = backA.closest(".toolbar");
    var top = document.createElement("a");
    top.className = "icon-btn top-back"; top.href = backA.getAttribute("href");
    top.setAttribute("aria-label", backA.textContent.trim() || L("Back", "Kembali")); top.title = top.getAttribute("aria-label");
    top.innerHTML = iconSvg("arrow-left");
    bar.insertBefore(top, bar.firstChild);
    backA.remove();
    var tbadges = document.createElement("span"); tbadges.className = "title-badges";
    $$(".badge", tb).forEach(function (b) { if (b.textContent.trim().length <= 32 && !b.closest("form")) tbadges.appendChild(b); });
    if (tbadges.children.length) h1.insertAdjacentElement("afterend", tbadges);
    var acts = document.createElement("span"); acts.className = "head-actions";
    $$("a.btn, button.btn", tb).forEach(function (b) {
      var u = b.querySelector("use"); var ic = u && (u.getAttribute("href") || "");
      if (b.closest("form") || b.matches(".btn:not(.outline):not(.ghost)") || !/#(download|printer|paperclip|external-link)$/.test(ic)) return;
      var label = b.textContent.trim();
      b.classList.add("icon-only"); b.setAttribute("aria-label", label); b.title = label;
      acts.appendChild(b);
    });
    if (acts.children.length) tw.insertAdjacentElement("afterend", acts);
    $$(".small.muted", tb).forEach(function (m) {
      if (m.closest("form") || m.textContent.trim().length > 60) return;
      var sub = tw.querySelector(".sub");
      if (!sub) { sub = document.createElement("div"); sub.className = "sub"; tw.appendChild(sub); }
      sub.textContent = (sub.textContent ? sub.textContent + " · " : "") + m.textContent.trim();
      m.remove();
    });
    $$("a:not(.btn)", tb).forEach(function (l) {
      if (l.closest("form")) return;
      var sub = tw.querySelector(".sub"), lt = l.textContent.trim();
      if (sub && sub.textContent.indexOf(lt) >= 0) { l.remove(); return; }
      if (!sub) { sub = document.createElement("div"); sub.className = "sub"; tw.appendChild(sub); }
      if (sub.textContent) sub.appendChild(document.createTextNode(" · "));
      sub.appendChild(l);
    });
    $$(".group", tb).forEach(function (g) { if (!g.children.length && !g.textContent.trim()) g.remove(); });
    if (!tb.children.length && !tb.textContent.trim()) tb.remove();
  })();

  // Keyboard open on phones: hide the bottom bar while typing.
  if (mobile) {
    var typing = function (el) { return el && el.matches && el.matches("input:not([type=checkbox]):not([type=radio]):not([type=file]):not([type=submit]):not([type=button]), textarea, select"); };
    document.addEventListener("focusin", function (e) { if (typing(e.target)) document.body.classList.add("kb-open"); });
    document.addEventListener("focusout", function () {
      setTimeout(function () { if (!typing(document.activeElement)) document.body.classList.remove("kb-open"); }, 120);
    });
  }

  // Phones: tabs that fit share the row evenly; longer rows scroll sideways.
  var fitTabs = function () {
    $$(".tabs").forEach(function (row) {
      row.classList.remove("fit");
      if (!phone) return;
      if (row.scrollWidth <= row.clientWidth + 1) row.classList.add("fit");
    });
  };
  fitTabs();
  window.addEventListener("resize", fitTabs);
}
wzBoot(document, false);

// Later blocks: wzBoot2 runs on load and for swapped-in content too.
function wzBoot2(ROOT) {

// Copy buttons: <button data-copy="#input">
document.addEventListener("click", (e) => {
  const b = e.target.closest("[data-copy]");
  if (!b) return;
  const el = document.querySelector(b.dataset.copy);
  if (!el) return;
  const done = () => { const t = b.textContent; b.textContent = "✓"; setTimeout(() => (b.textContent = t), 1500); };
  if (navigator.clipboard) navigator.clipboard.writeText(el.value || el.textContent).then(done, () => { el.select(); document.execCommand("copy"); done(); });
  else { el.select(); document.execCommand("copy"); done(); }
});

// Level select: divisions only for Manager and Staff.
ROOT.querySelectorAll("[data-level-select]").forEach((sel) => {
  const box = sel.closest("form").querySelector("[data-divisions]");
  if (!box) return;
  const sync = () => { box.hidden = !["MANAGER", "STAFF"].includes(sel.value); };
  sel.addEventListener("change", sync);
  sync();
});

// Bottom bar: mark the current section.
(() => {
  const path = location.pathname.indexOf("/backend/contracts") === 0 ? "/backend/docs" : location.pathname;
  let best = null;
  ROOT.querySelectorAll(".bottom-nav a[data-bn]").forEach((a) => {
    const h = a.getAttribute("href");
    if ((path === h || path.startsWith(h + "/")) && (!best || h.length > best.getAttribute("href").length)) best = a;
  });
  if (best) best.setAttribute("aria-current", "page");
})();

// <button data-toggle="#id"> shows/hides an inline form.
document.addEventListener("click", (e) => {
  const b = e.target.closest("[data-toggle]");
  if (!b) return;
  const el = document.querySelector(b.dataset.toggle);
  if (!el) return;
  el.hidden = !el.hidden;
  b.setAttribute("aria-expanded", String(!el.hidden));
  if (!el.hidden) el.querySelector("input,select,textarea")?.focus();
});

// Scrollable tab rows: keep the active tab in view.
ROOT.querySelectorAll(".tabs").forEach((row) => {
  const on = row.querySelector("a.on");
  if (on && row.scrollWidth > row.clientWidth) row.scrollLeft = on.offsetLeft - (row.clientWidth - on.offsetWidth) / 2;
});

// Tabs: a pill slides to the tapped tab (the page then loads as usual).
ROOT.querySelectorAll(".tabs").forEach((row) => {
  const links = [...row.querySelectorAll("a")];
  const on = row.querySelector("a.on");
  if (!on || links.length < 2) return;
  if (row.querySelector(".tab-pill")) return;
  const pill = document.createElement("span");
  pill.className = "tab-pill"; pill.setAttribute("aria-hidden", "true");
  row.prepend(pill);
  const place = (a) => {
    const ar = a.getBoundingClientRect(), rr = row.getBoundingClientRect();
    pill.style.width = ar.width + "px";
    pill.style.transform = "translateX(" + (ar.left - rr.left - row.clientLeft + row.scrollLeft) + "px)";
  };
  // Moves the pill to the active tab (animate = false jumps there, e.g. on load).
  row.wzPill = (animate) => {
    const cur = row.querySelector("a.on"); if (!cur) return;
    if (!animate) pill.style.transition = "none";
    place(cur);
    if (!animate) requestAnimationFrame(() => { pill.style.transition = ""; });
    if (row.scrollWidth > row.clientWidth) row.scrollTo({ left: cur.offsetLeft - (row.clientWidth - cur.offsetWidth) / 2, behavior: animate ? "smooth" : "auto" });
  };
  row.wzPill(false); row.classList.add("has-pill");
  links.forEach((a) => a.addEventListener("click", (e) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
    row.querySelectorAll("a.on").forEach((x) => x.classList.remove("on"));
    a.classList.add("on"); row.wzPill(true);
  }));
  window.addEventListener("resize", () => { const cur = row.querySelector("a.on"); if (cur) { pill.style.transition = "none"; place(cur); requestAnimationFrame(() => { pill.style.transition = ""; }); } });
});
// Things shown with data-toggle fade in.
document.addEventListener("click", (e) => {
  const b = e.target.closest("[data-toggle]");
  if (!b) return;
  const el = document.querySelector(b.dataset.toggle);
  if (el && !el.hidden) { el.classList.remove("reveal-in"); void el.offsetWidth; el.classList.add("reveal-in"); }
});

// Selects marked data-autosubmit apply right away (e.g. the report year).
ROOT.querySelectorAll("select[data-autosubmit]").forEach((sel) => sel.addEventListener("change", () => { const f = sel.form; if (f) (f.requestSubmit ? f.requestSubmit() : f.submit()); }));

// Client-side panels (Settings): one shows at a time, the last one is remembered, links to an anchor open its panel.
ROOT.querySelectorAll(".tabs[data-panels]").forEach((row) => {
  const key = "wc-panel-" + row.dataset.panels;
  const links = [...row.querySelectorAll('a[href^="#"]')];
  const panels = links.map((a) => document.getElementById(a.getAttribute("href").slice(1))).filter(Boolean);
  if (!panels.length) return;
  document.documentElement.classList.add("js-panels");
  const show = (id, focus) => {
    panels.forEach((p) => p.classList.toggle("on", p.id === id));
    links.forEach((a) => a.classList.toggle("on", a.getAttribute("href") === "#" + id));
    try { localStorage.setItem(key, id); } catch (_) {}
    if (row.wzPill) row.wzPill(!!focus);
  };
  const fromHash = () => { const h = location.hash.slice(1); if (!h) return null; const el = document.getElementById(h); const p = el && panels.find((x) => x.contains(el)); return p ? p.id : null; };
  let start = fromHash(); if (!start) { try { start = localStorage.getItem(key); } catch (_) {} }
  if (!panels.some((p) => p.id === start)) start = panels[0].id;
  show(start);
  const target = location.hash && document.getElementById(location.hash.slice(1));
  if (target && !panels.includes(target)) requestAnimationFrame(() => target.scrollIntoView({ block: "start" }));
  links.forEach((a) => a.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); show(a.getAttribute("href").slice(1), true); history.replaceState(null, "", location.pathname + location.search); }));
  requestAnimationFrame(() => row.wzPill && row.wzPill(false));
  // A required field in a hidden panel: open that panel so the browser can point at it.
  document.addEventListener("invalid", (e) => { const p = panels.find((x) => x.contains(e.target)); if (p && !p.classList.contains("on")) show(p.id); }, true);
});

// Phone list in Settings: "Add Number" shows the next empty slot; the bin clears and hides a slot (the first stays).
ROOT.querySelectorAll("[data-tel]").forEach((box) => {
  const add = box.parentElement.querySelector("[data-tel-add]");
  const slots = () => [...box.children];
  const sync = () => { if (add) add.hidden = !slots().some((d) => d.hidden); };
  if (add) add.addEventListener("click", () => { const d = slots().find((x) => x.hidden); if (d) { d.hidden = false; d.querySelector("input").focus(); } sync(); });
  box.addEventListener("click", (e) => {
    const b = e.target.closest("[data-tel-del]"); if (!b) return;
    const d = b.parentElement, inp = d.querySelector("input");
    inp.value = ""; inp.dispatchEvent(new Event("input", { bubbles: true }));
    if (slots().filter((x) => !x.hidden).length > 1) { d.hidden = true; box.appendChild(d); slots().forEach((x, i) => { x.querySelector("input").name = "phone" + (i + 1); }); }
    sync();
  });
  sync();
});

// Quotation terms editor: pick a template, add/delete points, drag the handle to reorder; numbers follow the order.
ROOT.querySelectorAll("[data-sk]").forEach((root) => {
  const eds = [...root.querySelectorAll("[data-sk-ed]")];
  const pick = (key) => {
    eds.forEach((f) => { f.hidden = f.dataset.skEd !== key; });
    root.querySelectorAll("[data-sk-pick]").forEach((a) => { if (a.dataset.skPick === key) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); });
    const sel = root.querySelector("[data-sk-select]"); if (sel) sel.value = key;
  };
  root.querySelectorAll("[data-sk-pick]").forEach((a) => a.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); pick(a.dataset.skPick); }));
  const want = new URLSearchParams(location.search).get("sk");
  if (want && eds.some((f) => f.dataset.skEd === want)) pick(want);
  const sel = root.querySelector("[data-sk-select]"); if (sel) sel.addEventListener("change", () => pick(sel.value));
  eds.forEach((form) => {
    const list = form.querySelector("[data-sk-pts]");
    const renumber = () => [...list.children].forEach((li, i) => { li.querySelector("b").textContent = (i + 1) + "."; });
    const changed = () => { renumber(); form.dispatchEvent(new Event("input", { bubbles: true })); };
    form.querySelector("[data-sk-add]").addEventListener("click", () => {
      const tpl = list.lastElementChild; if (!tpl) return;
      const li = tpl.cloneNode(true); const ta = li.querySelector("textarea"); ta.value = ""; ta.textContent = "";
      list.appendChild(li); changed(); ta.focus();
    });
    list.addEventListener("click", (e) => {
      const b = e.target.closest("[data-sk-del]"); if (b && list.children.length > 1) { b.closest("li").remove(); changed(); return; }
      const u = e.target.closest("[data-sk-up]"); if (u) { const li = u.closest("li"); if (li.previousElementSibling) { list.insertBefore(li, li.previousElementSibling); changed(); u.focus(); } }
    });
    let drag = null;
    list.addEventListener("dragstart", (e) => { const h = e.target.closest(".skp-drag"); if (!h) return; drag = h.closest("li"); e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setDragImage(drag, 20, 20); drag.style.opacity = ".5"; });
    list.addEventListener("dragover", (e) => {
      if (!drag) return; e.preventDefault();
      const over = e.target.closest("li"); if (!over || over === drag) return;
      const r = over.getBoundingClientRect(); list.insertBefore(drag, e.clientY > r.top + r.height / 2 ? over.nextSibling : over);
    });
    list.addEventListener("dragend", () => { if (drag) { drag.style.opacity = ""; drag = null; changed(); } });
    form.addEventListener("reset", () => setTimeout(() => location.reload(), 0));
  });
});

// Save bars: an "Unsaved changes" bubble appears while the fields of that part differ from what was loaded.
ROOT.querySelectorAll("[data-save-bar]").forEach((bar) => {
  const scope = bar.closest("[data-panel]") || bar.closest("form");
  const form = bar.closest("form");
  if (!scope || !form) return;
  const dirtyBadge = bar.querySelector("[data-dirty]");
  const fields = () => [...form.elements].filter((el) => el.name && scope.contains(el));
  const changed = (el) => (el.type === "checkbox" || el.type === "radio") ? el.checked !== el.defaultChecked : (el.tagName === "SELECT" ? [...el.options].some((o) => o.selected !== o.defaultSelected) : el.value !== el.defaultValue);
  const update = () => { if (dirtyBadge) dirtyBadge.hidden = !fields().some(changed); };
  form.addEventListener("input", update); form.addEventListener("change", update);
  form.addEventListener("submit", () => { form.dataset.submitting = "1"; });
  window.addEventListener("beforeunload", (e) => { if (!form.dataset.submitting && fields().some(changed)) { e.preventDefault(); e.returnValue = ""; } });
});
}
wzBoot2(document);

// Re-run the enhancements for content swapped into <main>; page-wide listeners are kept from the first run.
window.wzReboot = function (root) {
  const noop = () => {};
  document.addEventListener = noop; window.addEventListener = noop;
  try { wzBoot(root, true); wzBoot2(root); } finally { delete document.addEventListener; delete window.addEventListener; }
};

// Soft navigation: tabs, page numbers, column sorting and filter forms marked data-soft swap only the page content —
// no reload, the screen stays where it is, the pill glides and the new list fades in. Back/forward and refresh still work.
(() => {
  const main = document.querySelector("main.content");
  if (!main || !window.fetch || !window.DOMParser || !history.pushState) return;
  const SEL = ".tabs:not([data-panels]) a[href], .pager a[href], a.sort[href]";
  const rowKey = (row) => [...row.querySelectorAll("a")].map((a) => a.textContent.replace(/[\d.,()]+/g, "").trim()).join("|");
  let ctrl = null;
  const go = async (url, push) => {
    if (ctrl) ctrl.abort();
    ctrl = new AbortController();
    try { sessionStorage.setItem("wz-keep-scroll", ""); } catch (_) {}
    main.classList.add("swapping");
    let doc, finalUrl = url;
    try {
      const r = await fetch(url, { signal: ctrl.signal, credentials: "same-origin", headers: { "X-Soft-Nav": "1" } });
      finalUrl = r.url || url;
      const ct = r.headers.get("content-type") || "";
      if (!r.ok || !ct.includes("text/html") || new URL(finalUrl).pathname !== new URL(url, location.href).pathname) throw new Error("full");
      doc = new DOMParser().parseFromString(await r.text(), "text/html");
    } catch (e) {
      if (e && e.name === "AbortError") return;
      location.href = url; return;
    }
    const next = doc.querySelector("main.content");
    if (!next) { location.href = url; return; }
    // Lock the height and the scroll position first: moving the tab rows out for a moment must not let the page shrink.
    main.style.minHeight = main.offsetHeight + "px";
    const keepY = window.scrollY;
    document.documentElement.style.overflowAnchor = "none";
    // Keep the tab rows on screen (their pill is already gliding) and copy the new state into them.
    const olds = [...main.querySelectorAll(".tabs:not([data-panels])")];
    [...next.querySelectorAll(".tabs:not([data-panels])")].forEach((nr) => {
      const k = rowKey(nr);
      const or = olds.find((o) => !o.wzUsed && rowKey(o) === k);
      if (!or) return;
      or.wzUsed = true;
      const na = [...nr.querySelectorAll("a")], oa = [...or.querySelectorAll("a")];
      oa.forEach((a, i) => { a.href = na[i].getAttribute("href"); a.className = na[i].className; a.innerHTML = na[i].innerHTML; });
      nr.replaceWith(or);
      or.wzKept = true;
    });
    olds.forEach((o) => { delete o.wzUsed; });
    document.querySelectorAll("body > .sheet-more").forEach((s) => s.remove());
    main.replaceChildren(...next.childNodes);
    window.scrollTo(0, keepY);
    document.title = doc.title;
    const nt = doc.querySelector(".topbar .title-wrap"), ot = document.querySelector(".topbar .title-wrap");
    if (nt && ot) ot.innerHTML = nt.innerHTML;
    if (push) history.pushState({ wz: 1 }, "", finalUrl);
    window.wzReboot(main);
    main.querySelectorAll(".tabs").forEach((row) => { if (row.wzKept) { delete row.wzKept; if (row.wzPill) row.wzPill(true); } });
    main.classList.remove("swapping");
    main.classList.add("swapped");
    window.scrollTo(0, keepY);
    setTimeout(() => { main.classList.remove("swapped"); main.style.minHeight = ""; document.documentElement.style.overflowAnchor = ""; }, 280);
  };
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest(SEL);
    if (!a || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || a.target || a.hasAttribute("download")) return;
    const u = new URL(a.href, location.href);
    if (u.origin !== location.origin || u.pathname.startsWith("/files/")) return;
    if (u.hash && u.pathname === location.pathname && u.search === location.search) return;
    e.preventDefault();
    go(u.href, true);
  });
  document.addEventListener("submit", (e) => {
    const f = e.target;
    if (e.defaultPrevented || !f.matches || !f.matches("form[data-soft]") || (f.getAttribute("method") || "get").toLowerCase() !== "get") return;
    e.preventDefault();
    const u = new URL(f.getAttribute("action") || location.pathname, location.href);
    u.search = new URLSearchParams(new FormData(f)).toString();
    go(u.href, true);
  });
  history.replaceState({ wz: 1 }, "");
  window.addEventListener("popstate", (e) => { if (e.state && e.state.wz) go(location.href, false); });
})();

// Audit log "Details": the box sits under its row, as wide as the columns to its left allow; the row grows to fit it.
document.addEventListener("toggle", (e) => {
  const d = e.target;
  if (!d.classList || !d.classList.contains("det-pop")) return;
  const cell = d.closest("td"), table = d.closest("table"), box = d.querySelector(".det-box");
  if (!cell || !table || !box) return;
  if (window.matchMedia("(max-width: 640px)").matches) { cell.style.paddingBottom = ""; box.style.top = ""; return; }
  if (d.open) {
    const w = Math.min(table.clientWidth - 24, 640);
    box.style.setProperty("--det-w", w + "px");
    cell.style.paddingBottom = "";
    box.style.top = cell.offsetHeight - 6 + "px";
    cell.style.paddingBottom = box.offsetHeight + 14 + "px";
  } else {
    cell.style.paddingBottom = "";
  }
}, true);

// "⋯" menus: close on outside tap or Escape.
document.addEventListener("click", (e) => { document.querySelectorAll("details.more-menu[open]").forEach((d) => { if (!d.contains(e.target)) d.open = false; }); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") document.querySelectorAll("details.more-menu[open]").forEach((d) => { d.open = false; }); });

// Tables marked stack-sm become one small card per row on phones; each cell is labelled from its column heading.
function wzStackTables(root) {
  (root || document).querySelectorAll("table.stack-sm").forEach((tb) => {
    const heads = [...tb.querySelectorAll("thead th")].map((th) => th.textContent.replace(/[↑↓↕]/g, "").trim());
    tb.querySelectorAll("tbody tr").forEach((tr) => { [...tr.children].forEach((td, i) => { if (!td.hasAttribute("data-label") && heads[i] && !td.hasAttribute("colspan")) td.setAttribute("data-label", heads[i]); }); });
  });
}
wzStackTables(document);
(() => { const r = window.wzReboot; window.wzReboot = (root) => { r(root); wzStackTables(root); }; })();

// Copies of a live value (e.g. the total in a sticky form footer) follow the original.
document.querySelectorAll("[data-mirror]").forEach((m) => {
  const src = document.querySelector(m.getAttribute("data-mirror"));
  if (!src) return;
  const sync = () => { m.textContent = src.textContent; };
  sync();
  new MutationObserver(sync).observe(src, { childList: true, characterData: true, subtree: true });
});

// Date fields: the browser's picker stays, but the value reads "08 Jan 2027" everywhere instead of the device's
// own format (mm/dd/yyyy on many phones).
function wzDates(root) {
  const id = (document.documentElement.lang || "en") === "id";
  const MON = id ? ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"] : ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  (root || document).querySelectorAll('input[type="date"]:not([data-date-ok])').forEach((inp) => {
    inp.dataset.dateOk = "1";
    const wrap = document.createElement("span"); wrap.className = "date-wrap";
    inp.parentNode.insertBefore(wrap, inp); wrap.appendChild(inp);
    const out = document.createElement("span"); out.className = "date-text"; out.setAttribute("aria-hidden", "true");
    wrap.appendChild(out);
    const u = document.querySelector('use[href*="icons.svg"]');
    if (u) { const base = u.getAttribute("href").split("#")[0]; wrap.insertAdjacentHTML("beforeend", '<svg class="i date-ico" aria-hidden="true" focusable="false"><use href="' + base + '#calendar"></use></svg>'); }
    const fmt = () => {
      const v = inp.value;
      if (!v) { out.textContent = id ? "Pilih tanggal" : "Choose a date"; out.classList.add("ph"); return; }
      const [y, m, d] = v.split("-");
      out.textContent = d + " " + MON[parseInt(m, 10) - 1] + " " + y; out.classList.remove("ph");
    };
    inp.addEventListener("input", fmt); inp.addEventListener("change", fmt); fmt();
    inp.addEventListener("click", () => { try { if (inp.showPicker) inp.showPicker(); } catch (_) { /* not allowed here */ } });
  });
}
wzDates(document);
(() => { const r = window.wzReboot; window.wzReboot = (root) => { r(root); wzDates(root); }; })();
