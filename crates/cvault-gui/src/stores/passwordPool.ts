import { defineStore } from 'pinia';
import { ref, watch } from 'vue';

export interface PasswordEntry {
  id: string;
  password: string;
  label?: string;
  createdAt: number;
}

const STORAGE_KEY = 'cvault-password-pool';

// 静态加密密钥（16字节AES-128密钥）
const ENCRYPTION_KEY_HEX = '80976ff3a15e6cae2a0c8a1283a36256';

function hexToUint8Array(hex: string): Uint8Array {
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < hex.length; i += 2) {
    bytes[i / 2] = parseInt(hex.substring(i, i + 2), 16);
  }
  return bytes;
}

function uint8ArrayToHex(bytes: Uint8Array): string {
  return Array.from(bytes)
    .map(b => b.toString(16).padStart(2, '0'))
    .join('');
}

function base64ToArrayBuffer(base64: string): ArrayBuffer {
  const binaryString = atob(base64);
  const bytes = new Uint8Array(binaryString.length);
  for (let i = 0; i < binaryString.length; i++) {
    bytes[i] = binaryString.charCodeAt(i);
  }
  return bytes.buffer;
}

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = '';
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

export async function encryptText(plaintext: string): Promise<string> {
  const keyData = new Uint8Array(hexToUint8Array(ENCRYPTION_KEY_HEX)).slice().buffer as ArrayBuffer;
  const iv = crypto.getRandomValues(new Uint8Array(12)); // 12 bytes for GCM
  
  const key = await crypto.subtle.importKey(
    'raw',
    keyData,
    { name: 'AES-GCM' },
    false,
    ['encrypt']
  );
  
  const encoder = new TextEncoder();
  const data = encoder.encode(plaintext);
  
  const encrypted = await crypto.subtle.encrypt(
    { name: 'AES-GCM', iv },
    key,
    data
  );
  
  // 将IV和密文合并
  const result = new Uint8Array(iv.length + encrypted.byteLength);
  result.set(iv, 0);
  result.set(new Uint8Array(encrypted), iv.length);
  
  return arrayBufferToBase64(result.buffer);
}

export async function decryptText(ciphertext: string): Promise<string> {
  const keyData = new Uint8Array(hexToUint8Array(ENCRYPTION_KEY_HEX)).slice().buffer as ArrayBuffer;
  const data = new Uint8Array(base64ToArrayBuffer(ciphertext));
  
  // 提取IV（前12字节）和密文
  const iv = data.slice(0, 12);
  const encrypted = data.slice(12);
  
  const key = await crypto.subtle.importKey(
    'raw',
    keyData,
    { name: 'AES-GCM' },
    false,
    ['decrypt']
  );
  
  const decrypted = await crypto.subtle.decrypt(
    { name: 'AES-GCM', iv },
    key,
    encrypted
  );
  
  const decoder = new TextDecoder();
  return decoder.decode(decrypted);
}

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

function yamlScalar(value: string | undefined): string {
  if (value === undefined) return '""';
  return JSON.stringify(value);
}

function parseYamlScalar(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return '';
  if ((trimmed.startsWith('"') && trimmed.endsWith('"')) || (trimmed.startsWith("'") && trimmed.endsWith("'"))) {
    try {
      return JSON.parse(trimmed);
    } catch {
      return trimmed.slice(1, -1).replace(/''/g, "'");
    }
  }
  return trimmed;
}

export function serializePasswordPoolVault(entries: PasswordEntry[]): string {
  if (!entries.length) {
    return 'vault:\n  version: 1\n  passwords: []\n';
  }

  const lines = entries.map((entry) => {
    const createdAt = Number.isFinite(entry.createdAt) ? entry.createdAt : Date.now();
    return [
      '    - password: ' + yamlScalar(entry.password),
      '      label: ' + yamlScalar(entry.label ?? ''),
      '      createdAt: ' + String(createdAt),
    ].join('\n');
  });

  return 'vault:\n  version: 1\n  passwords:\n' + lines.join('\n') + '\n';
}

export function parsePasswordPoolVault(raw: string): PasswordEntry[] {
  const text = raw.replace(/^\uFEFF/, '').trim();
  if (!text) return [];

  const lines = text.split(/\r?\n/);
  const results: PasswordEntry[] = [];
  let current: Partial<PasswordEntry> | null = null;
  let inPasswords = false;

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;

    if (/^vault\s*:/.test(trimmed)) {
      continue;
    }

    if (/^version\s*:/.test(trimmed)) {
      continue;
    }

    if (/^passwords\s*:/.test(trimmed)) {
      const rest = trimmed.replace(/^passwords\s*:\s*/, '').trim();
      inPasswords = true;
      if (rest === '[]') {
        return [];
      }
      continue;
    }

    if (!inPasswords) continue;

    if (/^-\s*/.test(trimmed)) {
      if (current && typeof current.password === 'string' && current.password.length > 0) {
        const createdAt = Number.isFinite(current.createdAt) ? current.createdAt as number : Date.now();
        results.push({
          id: current.id ?? `import-${Date.now()}-${results.length}`,
          password: current.password,
          label: current.label,
          createdAt,
        });
      }
      current = {};
      const payload = trimmed.replace(/^-\s*/, '');
      if (!payload) continue;
      const keyValue = payload.match(/^([A-Za-z0-9_-]+)\s*:\s*(.*)$/);
      if (keyValue) {
        const [, key, value] = keyValue;
        if (key === 'password') current.password = parseYamlScalar(value);
        else if (key === 'label') current.label = parseYamlScalar(value);
        else if (key === 'createdAt') current.createdAt = Number(value) || Date.now();
      }
      continue;
    }

    if (!current || !trimmed.includes(':')) continue;
    const keyValue = trimmed.match(/^([A-Za-z0-9_-]+)\s*:\s*(.*)$/);
    if (!keyValue) continue;
    const [, key, value] = keyValue;
    if (key === 'password') current.password = parseYamlScalar(value);
    else if (key === 'label') current.label = parseYamlScalar(value);
    else if (key === 'createdAt') current.createdAt = Number(value) || Date.now();
  }

  if (current && typeof current.password === 'string' && current.password.length > 0) {
    const createdAt = Number.isFinite(current.createdAt) ? current.createdAt as number : Date.now();
    results.push({
      id: current.id ?? `import-${Date.now()}-${results.length}`,
      password: current.password,
      label: current.label,
      createdAt,
    });
  }

  return results.filter((entry) => typeof entry.password === 'string' && entry.password.length > 0);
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
