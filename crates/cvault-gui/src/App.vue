<template>
  <div class="app-container">
    <!-- 自定义标题栏 -->
    <div class="title-bar" data-tauri-drag-region>
      <div class="title-left">
        <div class="app-icon" aria-hidden="true">
          <svg viewBox="0 0 64 64" width="20" height="20" xmlns="http://www.w3.org/2000/svg">
            <!-- 盾牌（白色半透明，叠加在蓝色背景上） -->
            <path
              fill="#ffffff"
              d="M32 6 L52 14 L52 30 C52 44 42 54 32 58 C22 54 12 44 12 30 L12 14 Z"
            />
            <!-- 锁体（黄色） -->
            <rect x="24" y="30" width="16" height="13" rx="2" fill="#f5c518" />
            <!-- 锁扣（弧形，深色） -->
            <path
              d="M26 30 L26 26 C26 22 28 20 32 20 C36 20 38 22 38 26 L38 30"
              stroke="#f5c518"
              stroke-width="2.5"
              fill="none"
              stroke-linecap="round"
            />
            <!-- 锁孔 -->
            <circle cx="32" cy="36" r="1.8" fill="#1a3a6e" />
          </svg>
        </div>
        <span class="app-title">CryptoVault</span>
      </div>
      <div class="window-controls">
        <button class="win-btn" title="最小化" @click="minimize">─</button>
        <button class="win-btn" title="最大化" @click="toggleMaximize">□</button>
        <button class="win-btn win-close" title="关闭" @click="closeWindow">×</button>
      </div>
    </div>

    <!-- 标签页导航 -->
    <div class="tab-bar">
      <el-tabs v-model="activeTab" type="card" class="cvault-tabs">
        <el-tab-pane label="加密文件" name="encrypt-file">
          <EncryptFileView />
        </el-tab-pane>
        <el-tab-pane label="加密文件夹" name="encrypt-folder">
          <EncryptFolderView />
        </el-tab-pane>
        <el-tab-pane label="解密" name="decrypt">
          <DecryptView />
        </el-tab-pane>
        <el-tab-pane label="历史记录" name="history">
          <HistoryView />
        </el-tab-pane>
        <el-tab-pane label="设置" name="settings">
          <SettingsView />
        </el-tab-pane>
      </el-tabs>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { getCurrentWindow } from '@tauri-apps/api/window';
import EncryptFileView from './views/EncryptFileView.vue';
import EncryptFolderView from './views/EncryptFolderView.vue';
import DecryptView from './views/DecryptView.vue';
import HistoryView from './views/HistoryView.vue';
import SettingsView from './views/SettingsView.vue';

const activeTab = ref('encrypt-file');

async function minimize() {
  try {
    await getCurrentWindow().minimize();
  } catch (e) {
    console.error('minimize failed:', e);
  }
}

async function toggleMaximize() {
  try {
    const w = getCurrentWindow();
    if (await w.isMaximized()) await w.unmaximize();
    else await w.maximize();
  } catch (e) {
    console.error('toggleMaximize failed:', e);
  }
}

async function closeWindow() {
  try {
    await getCurrentWindow().close();
  } catch (e) {
    console.error('closeWindow failed:', e);
  }
}
</script>

<style>
* {
  margin: 0;
  padding: 0;
  box-sizing: border-box;
}

body {
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Microsoft YaHei", "PingFang SC", sans-serif;
  -webkit-user-select: none;
  user-select: none;
  transition: background 0.25s ease, color 0.25s ease;
}

/* 自定义标题栏 */
.title-bar {
  height: 38px;
  background: var(--cv-titlebar-bg);
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 0 8px 0 12px;
  border-bottom: 1px solid var(--cv-titlebar-border);
  -webkit-app-region: drag;
  app-region: drag;
  flex-shrink: 0;
  transition: background 0.25s ease, border-color 0.25s ease;
}

.title-left {
  display: flex;
  align-items: center;
  gap: 8px;
}

.app-icon svg { display: block; }

.app-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--cv-text-primary);
  letter-spacing: 0.3px;
  transition: color 0.25s ease;
}

.window-controls {
  display: flex;
  gap: 0;
  -webkit-app-region: no-drag;
  app-region: no-drag;
}

.win-btn {
  width: 40px;
  height: 32px;
  border: none;
  background: transparent;
  color: var(--cv-text-secondary);
  font-size: 14px;
  cursor: pointer;
  transition: background 0.15s, color 0.15s;
  border-radius: 4px;
  pointer-events: auto;
  user-select: none;
}

.win-btn:hover {
  background: var(--cv-bg-row-hover);
  color: var(--cv-text-primary);
}

.win-close:hover {
  background: var(--cv-close-hover-bg);
  color: var(--cv-close-hover-fg);
}

.app-container {
  height: 100vh;
  display: flex;
  flex-direction: column;
  background: #E8E8E8;
  transition: background 0.25s ease;
}

html[data-theme="dark"] .app-container {
  background: #202124;
}

.app-icon {
  width: 22px;
  height: 22px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: linear-gradient(135deg, #3b82f6 0%, #2563eb 100%);
  border-radius: 5px;
  box-shadow: 0 1px 2px rgba(59, 130, 246, 0.3);
  transition: background 0.25s ease, box-shadow 0.25s ease;
}

html[data-theme="dark"] .app-icon {
  /* 深色下保持盾牌+锁清晰：深蓝紫渐变背景 */
  background: linear-gradient(135deg, #3b5998 0%, #1e3a5f 100%);
  box-shadow: 0 1px 2px rgba(168, 199, 250, 0.3);
}

/* 标签页样式 */
.tab-bar {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.cvault-tabs {
  flex: 1 1 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  height: 100%;
}

.cvault-tabs :deep(.el-tabs__header) {
  margin: 0;
  padding: 8px 12px 0 12px;
  background: var(--cv-bg-app);
  border-bottom: 1px solid var(--cv-border);
  transition: background 0.25s ease, border-color 0.25s ease;
}

.cvault-tabs :deep(.el-tabs__item) {
  background: var(--cv-bg-card);
  color: var(--cv-text-secondary);
  border: 1px solid var(--cv-border);
  border-bottom: none;
  border-radius: 6px 6px 0 0;
  padding: 0 16px;
  height: 34px;
  line-height: 34px;
  font-size: 13px;
  transition: all 0.15s;
}

.cvault-tabs :deep(.el-tabs__item:hover) {
  color: var(--cv-primary);
}

.cvault-tabs :deep(.el-tabs__item.is-active) {
  background: var(--cv-bg-card);
  color: var(--cv-primary);
  border-bottom-color: var(--cv-bg-card);
  font-weight: 600;
}

.cvault-tabs :deep(.el-tabs__content) {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  padding: 0;
}

/* 让 tab pane 作为绝对定位 cvault-view 的锚点。
   强制 flex:1 让它撑满 tabs 区域的剩余高度，并设置 relative 让 inset:0 正确 */
.cvault-tabs :deep(.el-tab-pane) {
  position: relative;
  flex: 1 1 0;
  width: 100%;
  min-height: 0;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

/* 全局按钮主题色 */
.cvault-tabs :deep(.el-button) {
  border-radius: 5px;
}

.cvault-tabs :deep(.el-button--primary) {
  background: var(--cv-primary);
  border-color: var(--cv-primary);
}

.cvault-tabs :deep(.el-button--primary:hover) {
  background: var(--cv-primary-hover);
  border-color: var(--cv-primary-hover);
}

.cvault-tabs :deep(.el-button--success) {
  background: var(--cv-success);
  border-color: var(--cv-success);
}

.cvault-tabs :deep(.el-button--danger) {
  background: var(--cv-danger);
  border-color: var(--cv-danger);
}

/* 弹窗遮罩 */
:deep(.el-overlay) {
  background-color: rgba(0, 0, 0, 0.35) !important;
}

/* 弹窗基础风格 */
.el-dialog {
  border-radius: 8px;
  overflow: hidden;
}
</style>
