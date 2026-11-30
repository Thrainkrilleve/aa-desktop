/** Bitmap size for a CSS box at the screen's device pixel ratio. */

export type CanvasBox = {
  cssWidth: number;
  cssHeight: number;
  dpr: number;
  width: number;
  height: number;
};

export function canvasPixels(cssWidth: number, cssHeight: number, dpr: number): CanvasBox {
  const ratio = dpr > 0 && Number.isFinite(dpr) ? dpr : 1;
  const width = Math.max(1, Math.round(Math.max(cssWidth, 1) * ratio));
  const height = Math.max(1, Math.round(Math.max(cssHeight, 1) * ratio));
  return {
    cssWidth: Math.max(cssWidth, 1),
    cssHeight: Math.max(cssHeight, 1),
    dpr: ratio,
    width,
    height,
  };
}

/** Pointer position in CSS pixels, the same space as `setTransform(dpr, ...)`. */
export function pointerToCanvas(
  clientX: number,
  clientY: number,
  rectLeft: number,
  rectTop: number,
  rectWidth: number,
  rectHeight: number,
  cssWidth: number,
  cssHeight: number,
): [number, number] {
  const width = Math.max(rectWidth, 1);
  const height = Math.max(rectHeight, 1);
  return [
    ((clientX - rectLeft) / width) * cssWidth,
    ((clientY - rectTop) / height) * cssHeight,
  ];
}
