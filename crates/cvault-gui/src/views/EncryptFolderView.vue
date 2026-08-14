<template>
  <div class="cvault-view encrypt-folder-view">
    <!-- 工具栏 -->
    <div class="cvault-toolbar">
      <el-button class="btn-add" @click="addFolders" :disabled="running">
        <el-icon><FolderAdd /></el-icon>
        <span>添加文件夹</span>
      </el-button>
      <el-button :disabled="selectedFolders.length === 0 || running" @click="removeSelected">
        <el-icon><Delete /></el-icon>
        <span>移除</span>
      </el-button>
      <el-button :disabled="folderList.length === 0 || running" @click="removeAll">
        <el-icon><FolderDelete /></el-icon>
        <span>全部移除</span>
      </el-button>

      <div class="filter-section">
        <span class="filter-label">快速过滤：</span>
        <el-input
          v-model="filterText"
          placeholder="文件夹名称筛选"
          class="filter-input"
          clearable
        />
      </div>
    </div>

    <!-- 文件夹列表 -->
    <div class="cvault-table">
      <el-table
        :data="filteredFolderList"
        style="width: 100%"
        height="100%"
        :empty-text="emptyText"
        @selection-change="onSelectionChange"
        row-key="path"
      >
        <el-table-column type="selection" width="40" :selectable="() => !running" />
        <el-table-column prop="name" label="文件夹" min-width="160" show-overflow-tooltip />
        <el-table-column prop="parentPath" label="路径" min-width="220" show-overflow-tooltip>
          <template #default="{ row }">
            <span class="parent-path" @click="openParentInExplorer(row.parentPath)">
              {{ row.parentPath }}
            </span>
          </template>
        </el-table-column>
        <el-table-column prop="fileCount" label="文件数" width="90" align="center" />
        <el-table-column prop="size" label="大小" width="110">
          <template #default="{ row }">{{ formatSize(row.size) }}</template>
        </el-table-column>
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

    <!-- 底部 -->
    <div class="cvault-statusbar">
      <div class="status-left">
        <!-- BUG #4：左右显示改为上下显示 -->
        <div class="stat-stack">
          <span class="stat-line">文件夹 <strong>{{ folderList.length }}</strong> 个</span>
          <span class="stat-line">文件 <strong>{{ totalFileCount }}</strong> 个</span>
          <span v-if="running" class="stat-line">处理中 <strong>{{ runningCount }}</strong> / <strong>{{ folderList.length }}</strong></span>
        </div>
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
        <!-- 加密文件夹：自动删除源目录（无需用户手动选择） -->
      </div>

      <div class="status-center">
        <div class="center-block">
          <div class="ctrl-item">
            <span class="ctrl-label">压缩级别</span>
            <el-input-number
              v-model="settings.compressionLevel"
              :min="1" :max="22" :step="1"
              size="small"
              controls-position="right"
              :disabled="running"
              class="ctrl-input"
            />
          </div>
          <div class="ctrl-item">
            <OutputPathBar
              :mode="settings.outputMode"
              :dir="settings.customOutputDir"
              :disabled="running"
              @update:mode="(v) => (settings.outputMode = v)"
              @update:dir="(v) => (settings.customOutputDir = v)"
              @pick="pickOutputDir"
            />
          </div>
        </div>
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
      :title="'设置文件夹加密密码'"
      :show-folder-password="true"
      :initial-file-password="settings.lastFolderPassword"
      :initial-folder-password="settings.lastFolderOnlyPassword"
      @confirm="handlePasswordConfirm"
    />
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onUnmounted, onMounted } from 'vue';
import { FolderAdd, Delete, FolderDelete, Lock, CircleCheckFilled, VideoPlay } from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import PasswordDialog from '../components/PasswordDialog.vue';
import StatusCell from '../components/StatusCell.vue';
import OutputPathBar from '../components/OutputPathBar.vue';
import { pickFolders, pickFolder } from '../utils/dialog';
import { usePasswordPool } from '../stores/passwordPool';
import { useSettings } from '../stores/settings';
import { useHistoryStore } from '../stores/history';

interface FolderItem {
  name: string;
  path: string;
  parentPath: string;
  fileCount: number;
  size: number;
  status: 'pending' | 'running' | 'completed' | 'error';
  progress: number;
  error?: string;
}

const folderList = ref<FolderItem[]>([]);
const selectedFolders = ref<FolderItem[]>([]);
const filterText = ref('');
const passwordSet = ref(false);
const currentFilePassword = ref('');
const currentFolderPassword = ref('');
const showPasswordDialog = ref(false);
const running = ref(false);
const errorDialog = ref(false);
const errorText = ref('');

const emptyText = '请先添加文件夹再开始加密';

const passwordPool = usePasswordPool();
const settings = useSettings();
const historyStore = useHistoryStore();

let unlistenProgress: UnlistenFn | null = null;
const runningCount = computed(() => folderList.value.filter(f => f.status === 'running').length);
const totalFileCount = computed(() => folderList.value.reduce((s, f) => s + (f.fileCount || 0), 0));

// BUG #3：加密文件夹标签页独立的密码（与加密文件不互通）
onMounted(() => {
  if (settings.rememberPassword && settings.lastFolderPassword) {
    currentFilePassword.value = settings.lastFolderPassword;
    currentFolderPassword.value = settings.lastFolderOnlyPassword || settings.lastFolderPassword;
    passwordSet.value = true;
  }
});

onUnmounted(() => { if (unlistenProgress) unlistenProgress(); });

const filteredFolderList = computed(() => {
  if (!filterText.value.trim()) return folderList.value;
  const text = filterText.value.toLowerCase();
  return folderList.value.filter(f =>
    f.name.toLowerCase().includes(text) ||
    f.path.toLowerCase().includes(text)
  );
});

const canStart = computed(() =>
  folderList.value.some(f => f.status !== 'completed') && !!currentFilePassword.value && !running.value
);

// BUG #10 / BUG #1：选择文件夹后立即扫描（含子目录）；
// 并发扫描每个目录以提升 UX，扫描完成后立刻回填 fileCount / size。
async function addFolders() {
  try {
    const paths = await pickFolders('选择要加密的文件夹');
    if (!paths.length) return;

    // 先把所有新条目插入列表（占位 fileCount=0 / size=0），保证 UI 立即可见
    const newIdx: number[] = [];
    for (const p of paths) {
      const path = String(p);
      if (folderList.value.some(f => f.path === path)) continue;
      const name = path.replace(/[\\/]+$/, '').replace(/^.*[\\/]/, '');
      // 计算父目录路径：压缩加密后的 <folder>.cvault 会写入这里
      const sepIdx = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
      const parentPath = sepIdx > 0 ? path.slice(0, sepIdx) : '';
      newIdx.push(folderList.value.length);
      folderList.value.push({
        name,
        path,
        parentPath,
        fileCount: 0,
        size: 0,
        status: 'pending',
        progress: 0,
      });
    }

    // 并发扫描
    const tasks = newIdx.map((idx) => {
      const item = folderList.value[idx];
      if (!item) return Promise.resolve();
      return invoke<{ fileCount: number; totalSize: number }>(
        'scan_folder_info',
        { dir: item.path }
      )
        .then((info) => {
          if (folderList.value[idx]) {
            folderList.value[idx].fileCount = info.fileCount;
            folderList.value[idx].size = info.totalSize;
          }
        })
        .catch((e) => {
          console.warn('scan_folder_info failed', e);
        });
    });
    await Promise.allSettled(tasks);
  } catch (e) {
    ElMessage.error('打开文件夹选择器失败：' + (e as Error).message);
  }
}

function removeSelected() {
  const set = new Set(selectedFolders.value.map(f => f.path));
  folderList.value = folderList.value.filter(f => !set.has(f.path));
  selectedFolders.value = [];
}

function removeAll() {
  if (folderList.value.length === 0) return;
  folderList.value = [];
  selectedFolders.value = [];
}

function onSelectionChange(selection: FolderItem[]) {
  selectedFolders.value = selection;
}

function formatSize(value: number) {
  if (!value) return '-';
  if (value >= 1024 * 1024 * 1024) return `${(value / 1024 / 1024 / 1024).toFixed(2)} GB`;
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(2)} MB`;
  if (value >= 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${value} B`;
}

function handlePasswordConfirm(filePassword: string, folderPassword?: string, remember = true) {
  if (!filePassword) {
    ElMessage.warning('请输入文件加密密码');
    return;
  }
  currentFilePassword.value = filePassword;
  currentFolderPassword.value = folderPassword || filePassword;
  passwordSet.value = true;
  if (remember) {
    passwordPool.addPassword(filePassword, '文件');
    if (folderPassword && folderPassword !== filePassword) {
      passwordPool.addPassword(folderPassword, '文件夹');
    }
    // BUG #3：写入加密文件夹独立的 lastFolderPassword / lastFolderOnlyPassword
    settings.setLastFolderPasswords(filePassword, folderPassword, true);
  }
  ElMessage.success(remember ? '密码已设置并设为常用密码' : '密码已设置');
}

function showError(row: FolderItem, _msg: string) {
  errorText.value = `文件夹：${row.name}\n路径：${row.path}\n\n错误：${row.error || '未知错误'}`;
  errorDialog.value = true;
}

// 点击「路径」列 → 在资源管理器中打开该文件夹（压缩加密后输出的位置）
async function openParentInExplorer(parentPath: string) {
  if (!parentPath) return;
  try {
    await invoke('open_in_explorer', { path: parentPath });
  } catch (e) {
    ElMessage.warning('打开资源管理器失败：' + (e as Error).message);
  }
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
  if (!currentFilePassword.value) {
    ElMessage.warning('请先设置密码');
    showPasswordDialog.value = true;
    return;
  }
  if (folderList.value.length === 0) {
    ElMessage.warning('请先添加文件夹');
    return;
  }

  running.value = true;
  folderList.value.forEach(f => {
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
      const it = folderList.value.find(f => f.path === e.payload.path && f.status !== 'completed');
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

  let succ = 0;
  let failed = 0;
  const outputDir = settings.outputMode === 'custom' && settings.customOutputDir
    ? settings.customOutputDir
    : null;
  const folderPwd = currentFolderPassword.value;

  try {
    // 并行化：批量文件夹同时跑第一遍加密（IO 密集型并发收益最大）
    // 用信号量限制并发数 = 设置的线程数（避免压垮磁盘）
    const concurrency = Math.max(1, Math.min(settings.threads || 4, 8));
    const queue = folderList.value.filter(f => f.status !== 'completed');
    async function runOne(): Promise<void> {
      while (queue.length > 0) {
        const f = queue.shift();
        if (!f) return;
        try {
          // 用户最新需求的两遍加密流程：
          // 第一遍：使用文件密码对文件夹下每个文件（含子目录里的文件）加密 → <name>.cvault
          //        自动删除源文件；子文件夹本身不加密也不删除
          // 直接使用用户在设置标签页设的压缩级别（Rust 端有 clamp(1,22) 兜底）
          const fileEncryptLevel = Math.max(1, Math.min(22, settings.compressionLevel));
          let pass1;
          try {
            pass1 = await invoke<{ output: string | null; error: string | null; file_count: number }>(
              'encrypt_folder_batch',
              {
                folderPath: f.path,
                password: currentFilePassword.value,
                compression: fileEncryptLevel,
                threads: settings.threads,
                deleteSource: true,         // 加密后自动删除源文件
                outputDir: null,             // 输出到原目录（不另存）
                overwriteInPlace: false,
              }
            );
          } catch (e) {
            f.status = 'error';
            f.error = `第一遍加密异常：${(e as Error).message}`;
            failed++;
            continue;
          }
          if (pass1.error) {
            f.status = 'error';
            f.error = pass1.error;
            failed++;
            continue;
          }
          if (!pass1.output) {
            f.status = 'error';
            f.error = '第一遍加密未产生输出';
            failed++;
            continue;
          }

          // 第二遍：把整个目录（含子目录、含 pass1 加密后的 .cvault 文件）打包成 tar，
          //          再用「文件夹密码」加密 tar 流 → 输出单个 <folder>.cvault 文件
          // 根据状态栏输出模式决定保存位置：
          //   源目录 → 选择文件夹的父目录下生成 <folder>.cvault
          //   另存   → settings.customOutputDir 下生成 <folder>.cvault
          const pass2OutputDir = outputDir
            ? outputDir
            : f.parentPath; // 父目录（选择文件夹所在路径）
          let pass2Output: string | null;
          try {
            // 文件夹压缩加密的压缩级别：直接使用用户在设置标签页设的值
            // （Rust 端有 clamp(1,22) 兜底）。高压缩级别在 jpg 等已压缩数据上
            // 较慢，但搭配设置里的线程数可加速。
            const folderArchiveLevel = Math.max(1, Math.min(22, settings.compressionLevel));
            pass2Output = await invoke<string>(
              'encrypt_folder_archive',
              {
                folderPath: f.path,
                password: folderPwd,         // 文件夹密码（可与文件密码相同或不同）
                outputDir: pass2OutputDir,   // 显式输出目录
                compressionLevel: folderArchiveLevel,
                threads: settings.threads,   // 多线程压缩（设置标签页里设的线程数）
              }
            );
          } catch (e) {
            f.status = 'error';
            f.error = `第二遍加密异常：${(e as Error).message}`;
            failed++;
            continue;
          }

          if (!pass2Output) {
            f.status = 'error';
            f.error = '第二遍加密未产生输出';
            failed++;
            continue;
          }

          // 第三步：自动删除原选择文件夹（源目录模式下）
          // 如果用户在"另存"模式，源文件夹也照样删除（用户期望最终只保留 .cvault 加密包）
          try {
            await invoke<string>('remove_path_recursive', { path: f.path });
          } catch (e) {
            // 删除失败不致命，只是提示用户
            console.warn('删除源文件夹失败：', e);
          }

          f.fileCount = pass1.file_count || 0;
          f.status = 'completed';
          f.progress = 100;
          succ++;
          // 历史记录：源是原文件夹；目标是单个 <folder>.cvault 文件
          historyStore.addEntry({
            operation: 'encrypt',
            sourcePath: f.path,
            targetPath: pass2Output,
            status: 'success',
          });
        } catch (e) {
          f.status = 'error';
          f.error = (e as Error).message;
          failed++;
        }
      }
    }
    await Promise.all(Array.from({ length: concurrency }, runOne));
    const totalSucc = folderList.value.filter(f => f.status === 'completed').length;
    if (failed === 0) ElMessage.success(`加密完成，成功 ${totalSucc} 个文件夹`);
    else ElMessage.warning(`加密完成：成功 ${totalSucc}，失败 ${failed}`);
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
.encrypt-folder-view { display: flex; flex-direction: column; height: 100%; }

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

.center-block {
  display: flex;
  align-items: center;
  gap: 18px;
  flex-wrap: wrap;
  justify-content: center;
}

.ctrl-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.ctrl-label {
  font-size: 12px;
  color: #909399;
  white-space: nowrap;
}

.ctrl-input {
  width: 90px;
}

/* BUG #4：状态栏左边的统计信息改为上下垂直排列 */
.stat-stack {
  display: flex;
  flex-direction: column;
  gap: 2px;
  line-height: 1.3;
}
.stat-line {
  font-size: 12px;
  color: #606266;
}

/* BUG 修复：「路径」列可点击 */
.parent-path {
  color: #3b82f6;
  cursor: pointer;
  text-decoration: none;
  border-bottom: 1px dashed transparent;
  transition: all 0.15s;
}
.parent-path:hover {
  color: #1d4ed8;
  border-bottom-color: #3b82f6;
}

/* BUG #5：设置密码按钮显示对勾 */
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