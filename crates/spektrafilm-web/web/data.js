// Download a film data file from this site. `no-cache` makes the browser check
// with the server first, so an old cached copy is never used with a newer page.
export async function fetchData(name) {
  const response = await fetch(new URL(`data/${name}`, document.baseURI), { cache: "no-cache" });
  if (!response.ok) throw new Error(`the server answered with status ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}
