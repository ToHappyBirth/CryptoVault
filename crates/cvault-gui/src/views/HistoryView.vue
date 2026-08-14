<template>
  <div class="cvault-view history-view">
    <div class="cvault-toolbar history-toolbar">
      <div class="filter-section">
        <span class="filter-label">快速过滤：</span>
        <el-input v-model="filterText" placeholder="按路径筛选" class="filter-input" clearable />
      </div>
      <!-- BUG #9：保留历史记录便于查询，仅在用户主动「清空记录」时清除 -->
      <el-button :disabled="historyStore.entries.length === 0" type="danger" plain @click="confirmClear">
        清空记录
      </el-button>
    </div>

    <div class="cvault-table history-table">
      <el-table
        :data="filteredEntries"
        style="width: 100%"
        height="100%"
        :empty-text="emptyText"
      >
        <el-table-column prop="timestamp" label="时间" width="170">
          <template #default="{ row }">{{ formatTime(row.timestamp) }}</template>
        </el-table-column>
        <el-table-column prop="operation" label="操作" width="90" align="center">
          <template #default="{ row }">
            <el-tag :type="row.operation === 'encrypt' ? 'primary' : 'warning'" effect="light" size="small">
              {{ row.operation === 'encrypt' ? '加密' : '解密' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="sourcePath" label="源文件" min-width="260" show-overflow-tooltip>
          <template #default="{ row }">
            <span class="path-link" :class="{ disabled: !row.sourcePath }" @click="openInExplorer(row.sourcePath)">
              {{ row.sourcePath }}
            </span>
          </template>
        </el-table-column>
        <el-table-column prop="targetPath" label="目标文件" min-width="260" show-overflow-tooltip>
          <template #default="{ row }">
            <span class="path-link" :class="{ disabled: !row.targetPath }" @click="openInExplorer(row.targetPath)">
              {{ row.targetPath }}
            </span>
          </template>
        </el-table-column>
        <el-table-column label="状态" width="80" align="center">
          <template #default="{ row }">
            <el-tag :type="row.status === 'success' ? 'success' : 'danger'" effect="light" size="small">
              {{ row.status === 'success' ? '成功' : '失败' }}
            </el-tag>
          </template>
        </el-table-column>
      </el-table>
    </div>

    <!-- BUG #9：清空记录二次确认弹窗 -->
    <el-dialog v-model="clearConfirm" title="清空历史记录" width="380px" align-center>
      <p style="margin: 0 0 8px;">确定要清空全部 <strong>{{ historyStore.entries.length }}</strong> 条记录吗？</p>
      <p class="muted">该操作不可撤销，但不会影响已加密的文件本身。</p>
      <template #footer>
        <el-button @click="clearConfirm = false">取消</el-button>
        <el-button type="danger" @click="doClear">确认清空</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue';
import { ElMessage } from 'element-plus';
import { invoke } from '@tauri-apps/api/core';
import { useHistoryStore } from '../stores/history';

const historyStore = useHistoryStore();
const filterText = ref('');
const emptyText = '暂无操作记录';
const clearConfirm = ref(false);

const filteredEntries = computed(() => {
  if (!filterText.value.trim()) return historyStore.entries;
  const text = filterText.value.toLowerCase();
  return historyStore.entries.filter(e =>
    (e.sourcePath || '').toLowerCase().includes(text) ||
    (e.targetPath || '').toLowerCase().includes(text)
  );
});

function formatTime(ts: number) {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function confirmClear() {
  if (historyStore.entries.length === 0) return;
  clearConfirm.value = true;
}

function doClear() {
  historyStore.clearAll();
  clearConfirm.value = false;
  ElMessage.success('历史记录已清空');
}

// BUG 修复：源文件 / 目标文件 可点击 → 资源管理器中打开目录并定位到文件
async function openInExplorer(path: string) {
  if (!path) return;
  try {
    await invoke('open_in_explorer', { path });
  } catch (e) {
    ElMessage.warning('打开资源管理器失败：' + (e as Error).message);
  }
}
</script>

<style scoped>
.history-view { display: flex; flex-direction: column; height: 100%; }

.history-toolbar :deep(.el-button) { margin-left: 10px; }

.history-table { flex: 1; min-height: 0; }

.muted {
  color: #909399;
  font-size: 12.5px;
  margin: 0;
}

/* BUG 修复：路径可点击 */
.path-link {
  color: #3b82f6;
  cursor: pointer;
  text-decoration: none;
  border-bottom: 1px dashed transparent;
  transition: all 0.15s;
}
.path-link:hover {
  color: #1d4ed8;
  border-bottom-color: #3b82f6;
}
.path-link.disabled {
  color: #909399;
  cursor: default;
  border-bottom-color: transparent;
}
</style>