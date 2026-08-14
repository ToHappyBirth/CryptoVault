import { defineStore } from "pinia";
import { ref, watch } from "vue";

export interface HistoryEntry {
  id: string;
  timestamp: number;
  operation: "encrypt" | "decrypt";
  sourcePath: string;
  targetPath: string;
  status: "success" | "failed";
  error?: string;
}

const STORAGE_KEY = "cvault-history-v1";
const MAX_ENTRIES = 500;

function loadFromStorage(): HistoryEntry[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (e) => e && typeof e.id === "string" && typeof e.timestamp === "number"
    );
  } catch {
    return [];
  }
}

export const useHistoryStore = defineStore("history", () => {
  const entries = ref<HistoryEntry[]>(loadFromStorage());

  watch(
    entries,
    (val) => {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(val));
      } catch {
        // ignore quota errors
      }
    },
    { deep: true }
  );

  function addEntry(entry: Omit<HistoryEntry, "id" | "timestamp">) {
    entries.value.unshift({
      id: Date.now().toString() + Math.random().toString(36).slice(2, 9),
      timestamp: Date.now(),
      ...entry,
    });
    if (entries.value.length > MAX_ENTRIES) {
      entries.value = entries.value.slice(0, MAX_ENTRIES);
    }
  }

  function clearAll() {
    entries.value = [];
  }

  return { entries, addEntry, clearAll };
});