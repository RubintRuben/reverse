import { mount } from 'svelte';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import Overlay from './Overlay.svelte';
import RecIndicator from './RecIndicator.svelte';

// The same page serves the notification overlay and the recording indicator.
const isRec = (() => {
  try {
    return getCurrentWebviewWindow().label === 'recind';
  } catch {
    return location.hash.startsWith('#rec');
  }
})();
mount(isRec ? RecIndicator : Overlay, { target: document.getElementById('overlay') });
