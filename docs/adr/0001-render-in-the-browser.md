# Render photos entirely in the browser

The browser editor decodes, renders, and exports photos on the visitor's device. The photos never leave that device, slider changes do not wait on the network, and the project has no per-render server cost. In return, speed and memory limits depend on each visitor's browser and hardware.

## Considered options

- **Server rendering** could reuse the native f64 engine and support slower devices. It would require photo uploads and paid compute.
- **A browser preview with server export** would add a second system to run and would still require uploads. Reconsider it only if browser export cannot work, and only with the owner's approval.
