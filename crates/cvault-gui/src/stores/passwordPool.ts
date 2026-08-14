import { defineStore } from 'pinia';
import { ref, watch } from 'vue';

export interface PasswordEntry {
  id: string;
  password: string;
  label?: string;
  createdAt: number;
}

const STORAGE_KEY = 'cvault-password-pool';

function loadFromStorage(): PasswordEntry[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(p => p && typeof p.id === 'string' && typeof p.password === 'string');
  } catch {
    return [];
  }
}

export const usePasswordPool = defineStore('passwordPool', () => {
  const passwords = ref<PasswordEntry[]>(loadFromStorage());

  watch(passwords, (val) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(val));
    } catch {
      // ignore quota errors
    }
  }, { deep: true });

  function addPassword(password: string, label?: string) {
    if (passwords.value.some(p => p.password === password)) {
      return false;
    }
    passwords.value.push({
      id: Date.now().toString() + Math.random().toString(36).slice(2, 9),
      password,
      label,
      createdAt: Date.now(),
    });
    return true;
  }

  function removePassword(id: string) {
    passwords.value = passwords.value.filter(p => p.id !== id);
  }

  function removeMany(ids: string[]) {
    const idSet = new Set(ids);
    passwords.value = passwords.value.filter(p => !idSet.has(p.id));
  }

  function clearAll() {
    passwords.value = [];
  }

  return {
    passwords,
    addPassword,
    removePassword,
    removeMany,
    clearAll,
  };
});
