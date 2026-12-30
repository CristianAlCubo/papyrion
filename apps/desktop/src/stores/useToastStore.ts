import { create } from 'zustand';
import type { ToastTone } from '@papyrion/ui';

export interface AppToast {
  id: number;
  message: string;
  tone: ToastTone;
}

interface ToastState {
  toast: AppToast | null;
  showToast: (message: string, tone?: ToastTone) => void;
  clearToast: () => void;
}

let nextId = 1;

export const useToastStore = create<ToastState>((set) => ({
  toast: null,
  showToast: (message, tone = 'info') => {
    set({ toast: { id: nextId++, message, tone } });
  },
  clearToast: () => set({ toast: null }),
}));
