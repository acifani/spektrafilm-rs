const message = document.getElementById("message");

// A crash in WebAssembly, such as running out of memory, ends the editor.
function stopped(error) {
  if (!(error instanceof WebAssembly.RuntimeError)) return;
  message.textContent =
    "The editor stopped because of an unexpected error. It may have run out of memory. " +
    "Reload the page. If it happens again with the same photo, the editor cannot open that photo.";
  message.hidden = false;
}
addEventListener("error", (event) => stopped(event.error));
addEventListener("unhandledrejection", (event) => stopped(event.reason));

try {
  const { default: init } = await import("./spektrafilm-web.js");
  await init();
} catch (error) {
  message.textContent = `The editor could not load: ${error.message}. Reload the page to try again.`;
}
