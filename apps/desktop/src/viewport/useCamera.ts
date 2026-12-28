import { create } from "zustand";

import type { Camera } from "./camera";

export const useCamera = create<{ camera: Camera; setCamera(camera: Camera): void }>()((set) => ({
  camera: { zoom: 1, x: 0, y: 0 },
  setCamera: (camera) => set({ camera }),
}));
