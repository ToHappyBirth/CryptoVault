<template>
  <div class="cvault-view encrypt-file-view">
    <!-- 工具栏 -->
    <div class="cvault-toolbar">
      <el-button class="btn-add" @click="addFiles">
        <el-icon><Plus /></el-icon>
        <span>添加文件</span>
      </el-button>
      <el-button :disabled="selectedFiles.length === 0 || running" @click="removeSelected">
        <el-icon><Delete /></el-icon>
        <span>移除</span>
      </el-button>
      <el-button :disabled="fileList.length === 0 || running" @click="removeAll">
        <el-icon><FolderDelete /></el-icon>
        <span>全部移除</span>
      </el-button>

      <div class="filter-section">
        <span class="filter-label">快速过滤：</span>
        <el-input
          v-model="filterText"
          placeholder="文件名/类型筛选"
          class="filter-input"
          clearable
          size="default"
        />
      </div>
    </div>

    <!-- 文件列表 -->
    <div class="cvault-table">
      <el-table
        :data="filteredFileList"
        style="width: 100%"
        height="100%"
        :empty-text="emptyText"
        @selection-change="onSelectionChange"
        row-key="path"
      >
        <el-table-column type="selection" width="40" :selectable="() => !running" />
        <el-table-column prop="name" label="文件名" min-width="180" show-overflow-tooltip />
        <el-table-column prop="size" label="大小" width="100">
          <template #default="{ row }">{{ formatSize(row.size) }}</template>
        </el-table-column>
        <el-table-column prop="type" label="类型" width="100" show-overflow-tooltip />
        <el-table-column prop="path" label="路径" min-width="200" show-overflow-tooltip />
        <el-table-column label="状态" width="150" align="center">
          <template #default="{ row }">
            <StatusCell
              :status="row.status"
              :progress="row.progress"
              :error-message="row.error"
              verb="加密"
              @show-error="(m) => showError(row, m)"
            />
          </template>
        </el-table-column>
      </el-table>
    </div>

    <!-- 底部：左 / 中 / 右 -->
    <div class="cvault-statusbar">
      <div class="status-left">
        <span class="stat-text">
          文件数 <strong>{{ fileList.length }}</strong>
          <template v-if="running">
            · 处理中 <strong>{{ runningCount }}</strong> / <strong>{{ fileList.length }}</strong>
          </template>
        </span>
        <!-- BUG #5：对勾显示在按钮内 -->
        <el-button
          class="btn-password"
          :class="{ 'is-set': passwordSet }"
          :disabled="running"
          @click="showPasswordDialog = true"
        >
          <el-icon class="pwd-lock"><Lock /></el-icon>
          <span>设置密码</span>
          <el-icon v-if="passwordSet" class="pwd-check"><CircleCheckFilled /></el-icon>
        </el-button>
        <!-- BUG #6：删除源文件复选框与设置一同持久化 -->
        <el-checkbox v-model="settings.deleteSourceFile" :disabled="running">删除源文件</el-checkbox>
      </div>

      <div class="status-center">
        <OutputPathBar
          :mode="settings.outputMode"
          :dir="settings.customOutputDir"
          @update:mode="(v) => (settings.outputMode = v)"
          @update:dir="(v) => (settings.customOutputDir = v)"
          @pick="pickOutputDir"
        />
      </div>

      <div class="status-right">
        <!-- BUG #7：删除「关闭」按钮 -->
        <el-button
          type="primary"
          :disabled="!canStart"
          :loading="running"
          @click="startEncrypt"
        >
          <el-icon><VideoPlay /></el-icon>
          <span>{{ running ? '处理中…' : '开始' }}</span>
        </el-button>
      </div>
    </div>

    <!-- 错误详情弹窗 -->
    <el-dialog v-model="errorDialog" title="错误详情" width="520px">
      <div class="error-box">{{ errorText }}</div>
      <template #footer>
        <el-button type="primary" @click="errorDialog = false">关闭</el-button>
      </template>
    </el-dialog>

    <!-- 密码设置弹窗 -->
    <PasswordDialog
      v-model="showPasswordDialog"
      :title="'设置文件加密密码'"
      :show-folder-password="false"
      :initial-file-password="settings.lastFilePassword"
      @confirm="handlePasswordConfirm"
    />
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onUnmounted, onMounted, watch } from 'vue';
import { Plus, Delete, FolderDelete, Lock, CircleCheckFilled, VideoPlay } from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import PasswordDialog from '../components/PasswordDialog.vue';
import StatusCell from '../components/StatusCell.vue';
import OutputPathBar from '../components/OutputPathBar.vue';
import { pickFiles, pickFolder } from '../utils/dialog';
import { usePasswordPool } from '../stores/passwordPool';
import { useSettings } from '../stores/settings';
import { useHistoryStore } from '../stores/history';

interface FileItem {
  name: string;
  size: number;
  type: string;
  path: string;
  status: 'pending' | 'running' | 'completed' | 'error';
  progress: number;
  error?: string;
}

const fileList = ref<FileItem[]>([]);
const selectedFiles = ref<FileItem[]>([]);
const filterText = ref('');
const passwordSet = ref(false);
const currentPassword = ref('');
const showPasswordDialog = ref(false);
const running = ref(false);
const errorDialog = ref(false);
const errorText = ref('');

const emptyText = '请先添加文件再开始加密';
const passwordPool = usePasswordPool();
const settings = useSettings();
const historyStore = useHistoryStore();

let unlistenProgress: UnlistenFn | null = null;
const runningCount = computed(() => fileList.value.filter(f => f.status === 'running').length);

// BUG #3：挂载时仅沿用加密文件标签页独立的 lastFilePassword；与加密文件夹不互通
onMounted(() => {
  if (settings.rememberPassword && settings.lastFilePassword) {
    currentPassword.value = settings.lastFilePassword;
    passwordSet.value = true;
  }
});

onUnmounted(() => {
  if (unlistenProgress) unlistenProgress();
});

const filteredFileList = computed(() => {
  if (!filterText.value.trim()) return fileList.value;
  const text = filterText.value.toLowerCase();
  return fileList.value.filter(f =>
    f.name.toLowerCase().includes(text) ||
    f.type.toLowerCase().includes(text) ||
    f.path.toLowerCase().includes(text)
  );
});

const canStart = computed(() =>
  fileList.value.some(f => f.status !== 'completed') && !!currentPassword.value && !running.value
);

async function addFiles() {
  try {
    const paths = await pickFiles('选择要加密的文件');
    if (!paths.length) return;
    for (const p of paths) {
      const path = String(p);
      if (fileList.value.some(f => f.path === path)) continue;
      const name = path.replace(/^.*[\\/]/, '');
      const type = name.includes('.') ? name.split('.').pop()! : '';
      let size = 0;
      try {
        const meta = await invoke<{ size: number } | null>('get_file_meta', { path }).catch(() => null);
        if (meta && typeof meta.size === 'number') size = meta.size;
      } catch { size = 0; }
      fileList.value.push({
        name,
        size,
        type: type.toUpperCase() || 'FILE',
        path,
        status: 'pending',
        progress: 0,
      });
    }
  } catch (e) {
    ElMessage.error('打开文件选择器失败：' + (e as Error).message);
  }
}

function removeSelected() {
  const set = new Set(selectedFiles.value.map(f => f.path));
  fileList.value = fileList.value.filter(f => !set.has(f.path));
  selectedFiles.value = [];
}

function removeAll() {
  if (fileList.value.length === 0) return;
  fileList.value = [];
  selectedFiles.value = [];
}

function onSelectionChange(selection: FileItem[]) {
  selectedFiles.value = selection;
}

function formatSize(value: number) {
  if (!value) return '-';
  if (value >= 1024 * 1024 * 1024) return `${(value / 1024 / 1024 / 1024).toFixed(2)} GB`;
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(2)} MB`;
  if (value >= 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${value} B`;
}

// BUG #1：父组件不需要管理「不勾选时清空」的逻辑——PasswordDialog 已根据 remember
// 自行决定是否清空。这里只需信任 emit 的 password 值即可。
function handlePasswordConfirm(password: string, _folder?: string, remember = true) {
  if (!password) {
    ElMessage.warning('请输入密码');
    return;
  }
  currentPassword.value = password;
  passwordSet.value = true;
  if (remember) {
    passwordPool.addPassword(password, '文件');
    settings.setLastFilePassword(password, true);
  }
  ElMessage.success(remember ? '密码已设置并设为常用密码' : '密码已设置');
}

function showError(row: FileItem, _msg: string) {
  errorText.value = `文件：${row.name}\n路径：${row.path}\n\n错误：${row.error || '未知错误'}`;
  errorDialog.value = true;
}

async function pickOutputDir() {
  try {
    const dir = await pickFolder('选择输出目录');
    if (!dir) return;
    settings.customOutputDir = String(dir);
  } catch (e) {
    ElMessage.error('选择文件夹失败：' + (e as Error).message);
  }
}

async function startEncrypt() {
  if (!currentPassword.value) {
    ElMessage.warning('请先设置密码');
    showPasswordDialog.value = true;
    return;
  }
  if (fileList.value.length === 0) {
    ElMessage.warning('请先添加文件');
    return;
  }

  running.value = true;
  fileList.value.forEach(f => {
    if (f.status !== 'completed') {
      f.status = 'pending';
      f.progress = 0;
      f.error = undefined;
    }
  });

  if (unlistenProgress) unlistenProgress();
  unlistenProgress = await listen<{ phase: string; file: string; path: string; bytes: number; total: number }>(
    'encrypt-progress',
    (e) => {
      const it = fileList.value.find(f => f.path === e.payload.path && f.status !== 'completed');
      if (!it) return;
      const pct = e.payload.total > 0
        ? Math.min(100, Math.round((e.payload.bytes / e.payload.total) * 100))
        : 0;
      if (e.payload.phase === 'start') { it.status = 'running'; it.progress = 0; }
      else if (e.payload.phase === 'progress') { it.status = 'running'; it.progress = pct; }
      else if (e.payload.phase === 'file_complete') { it.status = 'completed'; it.progress = 100; }
      else if (e.payload.phase === 'error') {
        it.status = 'error'; it.progress = 0;
        it.error = '处理失败，请点击右侧感叹号查看详情';
      }
    }
  );

  try {
    const items = fileList.value.filter(f => f.status !== 'completed').map(f => ({ path: f.path, size: f.size }));
    const outputDir = settings.outputMode === 'custom' && settings.customOutputDir
      ? settings.customOutputDir
      : null;
    const results = await invoke<Array<{ path: string; output: string | null; error: string | null }>>(
      'encrypt_files_batch',
      {
        files: items,
        password: currentPassword.value,
        threads: settings.threads,
        deleteSource: settings.deleteSourceFile,
        outputDir,
      }
    );
    const byPath = new Map(results.map(r => [r.path, r]));
    let failed = 0;
    fileList.value.forEach((f) => {
      if (f.status === 'completed') return;
      const r = byPath.get(f.path);
      if (!r) return;
      if (r.error) {
        f.status = 'error';
        f.error = r.error;
        failed++;
      } else if (r.output) {
        f.status = 'completed';
        f.progress = 100;
        historyStore.addEntry({
          operation: 'encrypt',
          sourcePath: f.path,
          targetPath: r.output,
          status: 'success',
        });
      }
    });
    const totalSucc = fileList.value.filter(f => f.status === 'completed').length;
    if (failed === 0) ElMessage.success(`加密完成，成功 ${totalSucc} 个`);
    else ElMessage.warning(`加密完成：成功 ${totalSucc}，失败 ${failed}`);
  } catch (e) {
    ElMessage.error('加密失败：' + (e as Error).message);
  } finally {
    running.value = false;
    if (unlistenProgress) {
      unlistenProgress();
      unlistenProgress = null;
    }
  }
}

// 监听外部变化时同步显示（多标签页切换时密码可能跨视图访问）
watch(
  () => settings.lastFilePassword,
  (v) => {
    if (settings.rememberPassword && v && !currentPassword.value) {
      currentPassword.value = v;
      passwordSet.value = true;
    }
  }
);
</script>

<style scoped>
.encrypt-file-view { display: flex; flex-direction: column; height: 100%; }

.error-box {
  background: #fdf6f6;
  border: 1px solid #fde2e2;
  color: #5f2120;
  padding: 12px 14px;
  border-radius: 4px;
  font-family: ui-monospace, Menlo, Consolas, monospace;
  font-size: 12.5px;
  white-space: pre-wrap;
  word-break: break-all;
  max-height: 280px;
  overflow: auto;
}

.status-center {
  flex: 1;
  display: flex;
  justify-content: center;
  align-items: center;
  min-width: 0;
}

.btn-password {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.btn-password .pwd-lock {
  font-size: 14px;
}
.btn-password .pwd-check {
  font-size: 13px;
  color: #67c23a;
  margin-left: 2px;
}
.btn-password.is-set {
  border-color: #67c23a;
  color: #67c23a;
  background: #f0f9eb;
}
.btn-password.is-set :deep(.el-icon) {
  color: #67c23a;
}
</style>