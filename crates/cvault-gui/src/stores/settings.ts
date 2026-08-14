import { defineStore } from 'pinia';
import { ref, watch } from 'vue';

export type OutputMode = 'source' | 'custom';

/**
 * 主题模式：
 *  - light：浅色（默认，使用原有方案颜色）
 *  - dark：深色（黑灰背景 + 暖白文字 + 暖白按钮，不伤眼睛）
 */
export type ThemeMode = 'light' | 'dark';

/**
 * 应用设置持久化模型。
 *
 * 历史版本兼容：localStorage key 升级到 v6；
 * v5/v3 中 lastFilePassword / lastFolderPassword 已合并并保留为兼容字段。
 */
export interface AppSettings {
  compressionLevel: number;
  threads: number;
  outputMode: OutputMode;
  customOutputDir: string;

  // 主题：浅色 / 深色，持久化记忆
  theme: ThemeMode;

  // BUG #6：状态栏控件值独立持久化，下次打开时直接使用
  deleteSourceFile: boolean;        // 加密文件标签页
  deleteSourceFolder: boolean;      // 加密文件夹标签页

  // BUG #3：加密文件 / 加密文件夹 标签页独立的"上次密码"
  lastFilePassword?: string;        // 用于加密文件
  lastFolderPassword?: string;      // 用于加密文件夹（可能是文件密码）
  lastFolderOnlyPassword?: string;  // 用于加密文件夹（独立的文件夹密码）
  rememberPassword: boolean;
}

const STORAGE_KEY = 'cvault-settings-v6';

const defaults: AppSettings = {
  compressionLevel: 9,
  threads: 4,
  outputMode: 'source',
  customOutputDir: '',
  theme: 'light',
  deleteSourceFile: false,
  deleteSourceFolder: false,
  lastFilePassword: undefined,
  lastFolderPassword: undefined,
  lastFolderOnlyPassword: undefined,
  rememberPassword: true,
};

function loadFromStorage(): AppSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      // 兼容旧版本 cvault-settings-v5
      const oldRaw = localStorage.getItem('cvault-settings-v5');
      if (oldRaw) {
        const parsed = JSON.parse(oldRaw);
        return {
          ...defaults,
          compressionLevel: typeof parsed.compressionLevel === 'number' ? parsed.compressionLevel : defaults.compressionLevel,
          threads: typeof parsed.threads === 'number' ? parsed.threads : defaults.threads,
          outputMode: parsed.outputMode === 'custom' ? 'custom' : 'source',
          customOutputDir: typeof parsed.customOutputDir === 'string' ? parsed.customOutputDir : '',
          deleteSourceFile: typeof parsed.deleteSourceFile === 'boolean' ? parsed.deleteSourceFile : defaults.deleteSourceFile,
          deleteSourceFolder: typeof parsed.deleteSourceFolder === 'boolean' ? parsed.deleteSourceFolder : defaults.deleteSourceFolder,
          lastFilePassword: typeof parsed.lastFilePassword === 'string' ? parsed.lastFilePassword : undefined,
          lastFolderPassword: typeof parsed.lastFolderPassword === 'string' ? parsed.lastFolderPassword : undefined,
          lastFolderOnlyPassword: typeof parsed.lastFolderOnlyPassword === 'string' ? parsed.lastFolderOnlyPassword : undefined,
          rememberPassword: parsed.rememberPassword === false ? false : true,
          // v5 没存 theme，默认 light
          theme: defaults.theme,
        };
      }
      // 再兼容 v3
      const oldRaw3 = localStorage.getItem('cvault-settings-v3');
      if (oldRaw3) {
        const parsed = JSON.parse(oldRaw3);
        return {
          ...defaults,
          compressionLevel: typeof parsed.compressionLevel === 'number' ? parsed.compressionLevel : defaults.compressionLevel,
          threads: typeof parsed.threads === 'number' ? parsed.threads : defaults.threads,
          outputMode: parsed.outputMode === 'custom' ? 'custom' : 'source',
          customOutputDir: typeof parsed.customOutputDir === 'string' ? parsed.customOutputDir : '',
          lastFilePassword: typeof parsed.lastFilePassword === 'string' ? parsed.lastFilePassword : undefined,
          lastFolderPassword: typeof parsed.lastFolderPassword === 'string' ? parsed.lastFolderPassword : undefined,
        };
      }
      return { ...defaults };
    }
    const parsed = JSON.parse(raw);
    return {
      compressionLevel: typeof parsed.compressionLevel === 'number' ? parsed.compressionLevel : defaults.compressionLevel,
      threads: typeof parsed.threads === 'number' ? parsed.threads : defaults.threads,
      outputMode: parsed.outputMode === 'custom' ? 'custom' : 'source',
      customOutputDir: typeof parsed.customOutputDir === 'string' ? parsed.customOutputDir : '',
      theme: parsed.theme === 'dark' ? 'dark' : 'light',
      deleteSourceFile: typeof parsed.deleteSourceFile === 'boolean' ? parsed.deleteSourceFile : defaults.deleteSourceFile,
      deleteSourceFolder: typeof parsed.deleteSourceFolder === 'boolean' ? parsed.deleteSourceFolder : defaults.deleteSourceFolder,
      lastFilePassword: typeof parsed.lastFilePassword === 'string' ? parsed.lastFilePassword : undefined,
      lastFolderPassword: typeof parsed.lastFolderPassword === 'string' ? parsed.lastFolderPassword : undefined,
      lastFolderOnlyPassword: typeof parsed.lastFolderOnlyPassword === 'string' ? parsed.lastFolderOnlyPassword : undefined,
      rememberPassword: parsed.rememberPassword === false ? false : true,
    };
  } catch {
    return { ...defaults };
  }
}

export const useSettings = defineStore('settings', () => {
  const initial = loadFromStorage();
  const compressionLevel = ref<number>(initial.compressionLevel);
  const threads = ref<number>(initial.threads);
  const outputMode = ref<OutputMode>(initial.outputMode);
  const customOutputDir = ref<string>(initial.customOutputDir);
  const theme = ref<ThemeMode>(initial.theme);
  const deleteSourceFile = ref<boolean>(initial.deleteSourceFile);
  const deleteSourceFolder = ref<boolean>(initial.deleteSourceFolder);
  const lastFilePassword = ref<string | undefined>(initial.lastFilePassword);
  const lastFolderPassword = ref<string | undefined>(initial.lastFolderPassword);
  const lastFolderOnlyPassword = ref<string | undefined>(initial.lastFolderOnlyPassword);
  const rememberPassword = ref<boolean>(initial.rememberPassword);

  /**
   * 应用主题到 <html>：
   *  - light：移除 data-theme，原有方案颜色
   *  - dark：设置 data-theme="dark"，CSS 变量切到黑灰背景 + 暖白文字
   */
  function applyTheme(mode: ThemeMode) {
    const root = document.documentElement;
    if (mode === 'dark') {
      root.setAttribute('data-theme', 'dark');
    } else {
      root.removeAttribute('data-theme');
    }
  }

  // 启动时立即应用一次主题（避免首屏闪烁）
  // 注意：applyTheme 只能访问 document 全局对象，store 创建时可能 document 已就绪
  if (typeof document !== 'undefined') {
    applyTheme(theme.value);
  }

  // 主题变化时立即同步到 DOM（这样设置切换的瞬间全局就变色）
  watch(theme, (newVal) => {
    applyTheme(newVal);
  });

  watch(
    [
      compressionLevel,
      threads,
      outputMode,
      customOutputDir,
      theme,
      deleteSourceFile,
      deleteSourceFolder,
      lastFilePassword,
      lastFolderPassword,
      lastFolderOnlyPassword,
      rememberPassword,
    ],
    () => {
      try {
        const data: AppSettings = {
          compressionLevel: compressionLevel.value,
          threads: threads.value,
          outputMode: outputMode.value,
          customOutputDir: customOutputDir.value,
          theme: theme.value,
          deleteSourceFile: deleteSourceFile.value,
          deleteSourceFolder: deleteSourceFolder.value,
          lastFilePassword: lastFilePassword.value,
          lastFolderPassword: lastFolderPassword.value,
          lastFolderOnlyPassword: lastFolderOnlyPassword.value,
          rememberPassword: rememberPassword.value,
        };
        localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
      } catch {
        // ignore
      }
    },
    { deep: true }
  );

  function resolveOutputDir(sourcePath: string): string {
    if (outputMode.value === 'custom' && customOutputDir.value) {
      return customOutputDir.value;
    }
    const idx = Math.max(sourcePath.lastIndexOf('/'), sourcePath.lastIndexOf('\\'));
    if (idx > 0) return sourcePath.slice(0, idx);
    return '.';
  }

  /**
   * 记录加密文件标签页的密码。
   */
  function setLastFilePassword(pwd: string, remember = true) {
    if (remember && pwd) {
      lastFilePassword.value = pwd;
    }
  }

  /**
   * 记录加密文件夹标签页的密码：
   * - filePassword 文件密码（必填）
   * - folderOnlyPassword 文件夹独立密码（可选）
   */
  function setLastFolderPasswords(filePassword: string, folderOnlyPassword: string | undefined, remember = true) {
    if (remember && filePassword) {
      lastFolderPassword.value = filePassword;
      if (folderOnlyPassword && folderOnlyPassword !== filePassword) {
        lastFolderOnlyPassword.value = folderOnlyPassword;
      }
    }
  }

  return {
    compressionLevel,
    threads,
    outputMode,
    customOutputDir,
    theme,
    deleteSourceFile,
    deleteSourceFolder,
    lastFilePassword,
    lastFolderPassword,
    lastFolderOnlyPassword,
    rememberPassword,
    resolveOutputDir,
    setLastFilePassword,
    setLastFolderPasswords,
    applyTheme,
  };
});