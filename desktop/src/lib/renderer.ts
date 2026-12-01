export type RendererReport = {
  renderer: string;
  gpu: string;
  ok: boolean;
  detail: string;
};

export function rendererReport(): RendererReport {
  if (typeof document === "undefined") {
    return { renderer: "none", gpu: "unknown", ok: false, detail: "no document" };
  }
  const canvas = document.createElement("canvas");
  try {
    const gl = canvas.getContext("webgl2");
    if (gl) {
      const ext = gl.getExtension("WEBGL_debug_renderer_info");
      const gpu = ext ? String(gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) ?? "unknown") : "unknown";
      return { renderer: "webgl2", gpu, ok: true, detail: `webgl2 · ${gpu}` };
    }
    if (canvas.getContext("2d")) {
      return { renderer: "2d", gpu: "unknown", ok: true, detail: "2d canvas" };
    }
    return { renderer: "none", gpu: "unknown", ok: false, detail: "no WebGL2 or 2D context" };
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    return { renderer: "none", gpu: "unknown", ok: false, detail };
  }
}
