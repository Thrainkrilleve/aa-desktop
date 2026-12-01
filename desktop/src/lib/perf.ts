let overlayOn = false;
const overlayListeners = new Set<(enabled: boolean) => void>();
let ipc = 0;
let ipcStamp = 0;
let ipcRate = 0;
let frames = 0;
let frameStamp = 0;
let fps = 0;
let frameMs = 0;
let lastFrame = 0;
let running = false;
let raf = 0;

export function noteIpc(): void {
  ipc += 1;
  const now = nowMs();
  if (ipcStamp === 0) {
    ipcStamp = now;
  }
  const elapsed = (now - ipcStamp) / 1000;
  if (elapsed >= 1) {
    ipcRate = ipc / elapsed;
    ipc = 0;
    ipcStamp = now;
  }
}

export function ipcPerSecond(): number {
  return ipcRate;
}

export function framesPerSecond(): number {
  return fps;
}

export function frameTimeMs(): number {
  return frameMs;
}

export function setPerfOverlay(enabled: boolean): void {
  overlayOn = enabled;
  for (const listener of overlayListeners) {
    listener(enabled);
  }
  if (enabled) {
    start();
    return;
  }
  stop();
}

export function subscribeOverlay(listener: (enabled: boolean) => void): () => void {
  overlayListeners.add(listener);
  listener(overlayOn);
  return () => overlayListeners.delete(listener);
}

function start(): void {
  if (running || typeof requestAnimationFrame === "undefined") {
    return;
  }
  running = true;
  frames = 0;
  frameStamp = nowMs();
  lastFrame = frameStamp;
  const tick = (time: number) => {
    if (!running) {
      return;
    }
    frameMs = time - lastFrame;
    lastFrame = time;
    frames += 1;
    const elapsed = time - frameStamp;
    if (elapsed >= 500) {
      fps = (frames * 1000) / elapsed;
      frames = 0;
      frameStamp = time;
    }
    raf = requestAnimationFrame(tick);
  };
  raf = requestAnimationFrame(tick);
}

function stop(): void {
  running = false;
  if (typeof cancelAnimationFrame !== "undefined") {
    cancelAnimationFrame(raf);
  }
  fps = 0;
  frameMs = 0;
}

function nowMs(): number {
  return typeof performance === "undefined" ? Date.now() : performance.now();
}
