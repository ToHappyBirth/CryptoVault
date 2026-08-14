// 封装 Tauri 原生文件/文件夹选择，统一处理权限错误和取消
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';

function describeError(e: unknown): string {
  if (!e) return '未知错误';
  if (typeof e === 'string') return e;
  if (typeof e === 'object') {
    const obj = e as { message?: string; code?: string };
    if (obj.message) return obj.message;
    if (obj.code) return `代码 ${obj.code}`;
  }
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

export async function pickFiles(title = '选择文件', filters?: { name: string; extensions: string[] }[]) {
  try {
    const selected = await openDialog({
      multiple: true,
      directory: false,
      title,
      filters,
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  } catch (e) {
    throw new Error(describeError(e));
  }
}

export async function pickFolders(title = '选择文件夹') {
  try {
    const selected = await openDialog({
      multiple: true,
      directory: true,
      title,
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  } catch (e) {
    throw new Error(describeError(e));
  }
}

export async function pickFolder(title = '选择文件夹') {
  try {
    const selected = await openDialog({
      multiple: false,
      directory: true,
      title,
    });
    if (!selected) return null;
    return Array.isArray(selected) ? selected[0] ?? null : selected;
  } catch (e) {
    throw new Error(describeError(e));
  }
}

export async function pickSaveFile(title = '保存文件', filters?: { name: string; extensions: string[] }[]) {
  try {
    return await saveDialog({ title, filters });
  } catch (e) {
    throw new Error(describeError(e));
  }
}

export { describeError };
