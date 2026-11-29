"use strict";
(() => {
  const data = { page: "spektrafilm hw-check (throwaway)" };
  const $ = (id) => document.getElementById(id);
  const base = location.href.replace(/[^/]*$/, "");
  const scrub = (text) => [base, location.origin, location.host]
    .filter((s) => s && s !== "null")
    .reduce((t, s) => t.split(s).join("<page>/"), text);

  function text() {
    const all = {
      ...data,
      human: {
        pattern_moves: $("saw-moving").checked,
        both_sliders_change_it: $("saw-slider").checked,
        path1_purple: $("path1").value,
        path2_purple: $("path2").value,
        path3_purple: $("path3").value,
      },
    };
    return JSON.stringify(all, (_, v) => (typeof v === "string" ? scrub(v) : v), 2);
  }
  function refresh() {
    if (document.activeElement !== $("json")) $("json").value = text();
  }
  window.hwSet = (section, value) => {
    data[section] = value;
    refresh();
  };
  for (const id of ["saw-moving", "saw-slider", "path1", "path2", "path3"]) {
    $(id).addEventListener("change", refresh);
  }
  $("copy").addEventListener("click", async () => {
    const t = text();
    $("json").value = t;
    try {
      await navigator.clipboard.writeText(t);
      $("copy-status").textContent = "Copied.";
    } catch (e) {
      $("json").focus();
      $("json").select();
      $("copy-status").textContent = "Copy failed (" + (e && e.name) + "). The text is selected below, so you can copy it by hand or use Download results.";
    }
  });
  $("download").addEventListener("click", () => {
    const url = URL.createObjectURL(new Blob([text()], { type: "application/json" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = "hw-check-results.json";
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    $("copy-status").textContent = "Download requested.";
  });
  refresh();
})();
