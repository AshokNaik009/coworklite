// A worker's clock keeps its pace while the window is hidden.
setInterval(() => postMessage(null), 15);
