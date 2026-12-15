// Applied before first paint to avoid a light flash in dark mode.
try { if (localStorage.getItem("wc-theme") === "dark") document.documentElement.classList.add("dark"); } catch (e) {}
