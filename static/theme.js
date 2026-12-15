// Applied before first paint: saved choice wins, otherwise follow the operating system.
try {
  var t = localStorage.getItem("wc-theme");
  if (t === "dark" || (!t && window.matchMedia && matchMedia("(prefers-color-scheme: dark)").matches)) document.documentElement.classList.add("dark");
} catch (e) {}
