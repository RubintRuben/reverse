import { fly, fade } from 'svelte/transition';

// Page transitions that keep frosted glass intact. Animating a container's
// opacity makes it a "backdrop root" in Chromium: the glass panels inside it
// then blur only the (empty) container instead of the wallpaper, and the blur
// pops in when the animation ends. On wallpaper themes the pages therefore
// only slide; elsewhere they slide and fade as before.
const glass = () => !!document.documentElement.dataset.wp;

export function pageIn(node, params = {}) {
  if (!glass()) return fly(node, params);
  const { x = 0, y = 0, duration = 300, delay = 0, easing } = params;
  return { delay, duration, easing, css: (t, u) => `transform: translate(${u * x}px, ${u * y}px)` };
}

export function bodyIn(node, params = {}) {
  if (!glass()) return fade(node, params);
  return { duration: 0 };
}
