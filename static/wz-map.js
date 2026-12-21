// Peta titik koordinat (Leaflet + OpenStreetMap). [data-map] = peta; data-map-input="#id" = isian koordinat yang ikut
// berubah saat pin dipindah (tanpa itu: hanya tampil). Tombol [data-map-locate] memakai lokasi perangkat.
(function () {
  if (!window.L) return;
  L.Icon.Default.imagePath = "/static/vendor/leaflet/images/";
  var parse = function (v) {
    var m = String(v || "").split(/[,;]/).map(function (x) { return parseFloat(x.trim()); });
    return m.length === 2 && isFinite(m[0]) && isFinite(m[1]) && Math.abs(m[0]) <= 90 && Math.abs(m[1]) <= 180 ? m : null;
  };
  var fmt = function (ll) { return ll.lat.toFixed(6) + ", " + ll.lng.toFixed(6); };
  document.querySelectorAll("[data-map]").forEach(function (el) {
    var input = el.getAttribute("data-map-input") ? document.querySelector(el.getAttribute("data-map-input")) : null;
    var start = parse(input ? input.value : el.getAttribute("data-map"));
    var map = L.map(el, { scrollWheelZoom: false }).setView(start || [-6.2, 106.82], start ? 16 : 10);
    L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", { maxZoom: 19, attribution: "© OpenStreetMap" }).addTo(map);
    var marker = start ? L.marker(start, { draggable: !!input }).addTo(map) : null;
    if (!input) return;
    var set = function (ll, pan) {
      if (!marker) { marker = L.marker(ll, { draggable: true }).addTo(map); marker.on("dragend", function () { set(marker.getLatLng(), false); }); }
      else marker.setLatLng(ll);
      input.value = fmt(L.latLng(ll));
      input.dispatchEvent(new Event("input", { bubbles: true }));
      if (pan) map.setView(ll, Math.max(map.getZoom(), 16));
    };
    if (marker) marker.on("dragend", function () { set(marker.getLatLng(), false); });
    map.on("click", function (e) { set(e.latlng, false); });
    input.addEventListener("change", function () { var p = parse(input.value); if (p) set(L.latLng(p[0], p[1]), true); });
    var btn = el.parentElement.querySelector("[data-map-locate]");
    if (btn) {
      if (!navigator.geolocation) btn.hidden = true;
      btn.addEventListener("click", function () {
        btn.setAttribute("aria-busy", "true");
        navigator.geolocation.getCurrentPosition(function (pos) {
          btn.removeAttribute("aria-busy");
          set(L.latLng(pos.coords.latitude, pos.coords.longitude), true);
        }, function () {
          btn.removeAttribute("aria-busy");
          var hint = el.parentElement.querySelector("[data-map-hint]");
          if (hint) hint.textContent = document.documentElement.lang === "en" ? "Your location could not be read. Place the pin on the map instead." : "Lokasi Anda tidak dapat dibaca. Silakan pasang pin di peta.";
        }, { enableHighAccuracy: true, timeout: 10000 });
      });
    }
  });
})();
