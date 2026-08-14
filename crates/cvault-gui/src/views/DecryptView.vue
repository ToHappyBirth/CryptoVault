<template>
  <div class="cvault-view decrypt-view">
    <!-- 工具栏 -->
    <div class="cvault-toolbar">
      <el-button class="btn-add" @click="addEncryptedFiles" :disabled="running">
        <el-icon><DocumentAdd /></el-icon>
        <span>添加加密文件</span>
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
          placeholder="文件名筛选"
          class="filter-input"
          clearable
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
        <el-table-column prop="name" label="文件名" min-width="200" show-overflow-tooltip />
        <el-table-column prop="size" label="大小" width="100">
          <template #default="{ row }">{{ formatSize(row.size) }}</template>
        </el-table-column>
        <el-table-column prop="path" label="路径" min-width="200" show-overflow-tooltip />
        <el-table-column label="状态" width="150" align="center">
          <template #default="{ row }">
            <StatusCell
              :status="row.status"
              :progress="row.progress"
              :error-message="row.error"
              verb="解密"
              @show-error="(m) => showError(row, m)"
            />
          </template>
        </el-table-column>
      </el-table>
    </div>

    <!-- 底部 -->
    <div class="cvault-statusbar">
      <div class="status-left">
        <span class="stat-text">
          文件数 <strong>{{ fileList.length }}</strong>
          <template v-if="running">
            · 处理中 <strong>{{ runningCount }}</strong> / <strong>{{ fileList.length }}</strong>
          </template>
        </span>
        <!-- BUG #8：密码池按钮显示密码数量，删除右侧对勾 -->
        <el-button
          class="btn-pool"
          :disabled="running"
          @click="showPoolDialog = true"
        >
          <el-icon><Key /></el-icon>
          <span>密码池</span>
          <span class="pool-count">({{ passwordPool.passwords.length }})</span>
        </el-button>
        <!-- BUG #6：删除源文件复选框与设置一同持久化 -->
        <el-checkbox v-model="settings.deleteSourceFile" :disabled="running">删除源文件</el-checkbox>
      </div>

      <div class="status-center">
        <OutputPathBar
          :mode="settings.outputMode"
          :dir="settings.customOutputDir"
          :disabled="running"
          @update:mode="(v) => (settings.outputMode = v)"
          @update:dir="(v) => (settings.customOutputDir = v)"
          @pick="pickOutputDir"
        />
      </div>

      <div class="status-right">
        <!-- BUG #7：删除「关闭」按钮 -->
        <!-- BUG #8：密码池为空时开始按钮不可用 -->
        <el-button
          type="primary"
          :disabled="!canStart"
          :loading="running"
          @click="startDecrypt"
        >
          <el-icon><VideoPlay /></el-icon>
          <span>{{ running ? '处理中…' : '开始解密' }}</span>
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

    <!-- 密码池弹窗 -->
    <PasswordPoolDialog v-model="showPoolDialog" />
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onUnmounted } from 'vue';
import { DocumentAdd, Delete, FolderDelete, Key, VideoPlay } from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import PasswordPoolDialog from '../components/PasswordPoolDialog.vue';
import StatusCell from '../components/StatusCell.vue';
import OutputPathBar from '../components/OutputPathBar.vue';
import { pickFiles, pickFolder } from '../utils/dialog';
import { usePasswordPool } from '../stores/passwordPool';
import { useSettings } from '../stores/settings';
import { useHistoryStore } from '../stores/history';

interface DecryptFileItem {
  name: string;
  size: number;
  path: string;
  status: 'pending' | 'running' | 'completed' | 'error';
  progress: number;
  error?: string;
}

const fileList = ref<DecryptFileItem[]>([]);
const selectedFiles = ref<DecryptFileItem[]>([]);
const filterText = ref('');
const showPoolDialog = ref(false);
const running = ref(false);
const errorDialog = ref(false);
const errorText = ref('');

const emptyText = '请先添加加密文件再开始解密';

const passwordPool = usePasswordPool();
const settings = useSettings();
const historyStore = useHistoryStore();

let unlistenProgress: UnlistenFn | null = null;
const runningCount = computed(() => fileList.value.filter(f => f.status === 'running').length);

onUnmounted(() => { if (unlistenProgress) unlistenProgress(); });

const filteredFileList = computed(() => {
  if (!filterText.value.trim()) return fileList.value;
  const text = filterText.value.toLowerCase();
  return fileList.value.filter(f =>
    f.name.toLowerCase().includes(text) ||
    f.path.toLowerCase().includes(text)
  );
});

// BUG #8：密码池为空时不能开始解密
const canStart = computed(() =>
  fileList.value.some(f => f.status !== 'completed') && passwordPool.passwords.length > 0 && !running.value
);

async function addEncryptedFiles() {
  try {
    const paths = await pickFiles('选择要解密的文件', [
      { name: '加密文件', extensions: ['zst', 'zip', 'rar', '7z'] },
    ]);
    if (!paths.length) return;
    for (const p of paths) {
      const path = String(p);
      if (fileList.value.some(f => f.path === path)) continue;
      const name = path.replace(/^.*[\\/]/, '');
      let size = 0;
      try {
        const meta = await invoke<{ size: number } | null>('get_file_meta', { path }).catch(() => null);
        if (meta && typeof meta.size === 'number') size = meta.size;
      } catch { size = 0; }
      fileList.value.push({
        name, size, path, status: 'pending', progress: 0,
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

function onSelectionChange(selection: DecryptFileItem[]) {
  selectedFiles.value = selection;
}

function formatSize(value: number) {
  if (!value) return '-';
  if (value >= 1024 * 1024 * 1024) return `${(value / 1024 / 1024 / 1024).toFixed(2)} GB`;
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(2)} MB`;
  if (value >= 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${value} B`;
}

function showError(row: DecryptFileItem, _msg: string) {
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

async function startDecrypt() {
  if (passwordPool.passwords.length === 0) {
    ElMessage.warning('请先在密码池中添加密码');
    showPoolDialog.value = true;
    return;
  }
  if (fileList.value.length === 0) {
    ElMessage.warning('请先添加加密文件');
    return;
  }
  // BUG 修复：自动用密码池里的密码依次尝试解密（前端不弹窗选择）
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
    'decrypt-progress',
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
        it.error = '解密失败（密码错误或文件损坏），点击感叹号查看详情';
      }
    }
  );

  try {
    const items = fileList.value.filter(f => f.status !== 'completed').map(f => ({ path: f.path, size: f.size }));
    const outputDir = settings.outputMode === 'custom' && settings.customOutputDir
      ? settings.customOutputDir
      : null;
    // 把密码池里所有密码一次性传过去；后端会自动按顺序试每个文件
    const passwords = passwordPool.passwords.map(p => p.password);
    const results = await invoke<Array<{ path: string; output: string | null; error: string | null }>>(
      'decrypt_files_batch',
      {
        files: items,
        passwords,
        threads: settings.threads,
        deleteSource: settings.deleteSourceFile,
        outputDir,
      }
    );
    const byPath = new Map(results.map(r => [r.path, r]));
    let failed = 0;
    fileList.value.forEach(f => {
      if (f.status === 'completed') return;
      const r = byPath.get(f.path);
      if (!r) return;
      if (r.error) { f.status = 'error'; f.error = r.error; failed++; }
      else if (r.output) {
        f.status = 'completed';
        f.progress = 100;
        historyStore.addEntry({
          operation: 'decrypt',
          sourcePath: f.path,
          targetPath: r.output,
          status: 'success',
        });
      }
    });
    const totalSucc = fileList.value.filter(f => f.status === 'completed').length;
    if (failed === 0) ElMessage.success(`解密完成，成功 ${totalSucc} 个`);
    else ElMessage.warning(`解密完成：成功 ${totalSucc}，失败 ${failed}`);
  } catch (e) {
    ElMessage.error('解密失败：' + (e as Error).message);
  } finally {
    running.value = false;
    if (unlistenProgress) {
      unlistenProgress();
      unlistenProgress = null;
    }
  }
}
</script>

<style scoped>
.decrypt-view { display: flex; flex-direction: column; height: 100%; }

.status-center {
  flex: 1;
  display: flex;
  justify-content: center;
  align-items: center;
  min-width: 0;
}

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

/* BUG #8：密码池按钮内显示数量 */
.btn-pool {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.pool-count {
  font-size: 12px;
  color: #909399;
  font-variant-numeric: tabular-nums;
  margin-left: 2px;
}
</style>