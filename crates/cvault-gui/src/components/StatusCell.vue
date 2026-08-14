<template>
  <span class="status-cell" :class="`status-${rowStatus}`" @click="onClick">
    <!-- pending -->
    <template v-if="rowStatus === 'pending'">
      <span class="dot pending-dot" />
      <span class="text">待{{ verb }}</span>
    </template>

    <!-- running with progress -->
    <template v-else-if="rowStatus === 'running' || rowStatus === 'encrypting' || rowStatus === 'decrypting'">
      <div class="progress-track" :title="`${progress}%`">
        <div class="progress-fill" :style="{ width: progress + '%' }" />
      </div>
      <span class="text progress-text">{{ progress }}%</span>
    </template>

    <!-- completed -->
    <template v-else-if="rowStatus === 'completed'">
      <el-icon class="status-icon completed-icon"><CircleCheckFilled /></el-icon>
      <span class="text">已完成</span>
    </template>

    <!-- error -->
    <template v-else-if="rowStatus === 'error'">
      <el-tooltip
        :content="errorMessage || '处理失败，点击查看详情'"
        placement="top"
        :show-after="150"
      >
        <el-icon class="status-icon error-icon" @click.stop="onErrorClick"><WarningFilled /></el-icon>
      </el-tooltip>
      <span class="text error-text">失败</span>
    </template>
  </span>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { CircleCheckFilled, WarningFilled } from '@element-plus/icons-vue';

const props = defineProps<{
  status: 'pending' | 'encrypting' | 'decrypting' | 'running' | 'completed' | 'error';
  progress: number;
  errorMessage?: string;
  verb?: string;        // "加密" / "解密"
}>();

const emit = defineEmits<{
  (e: 'show-error', msg: string): void;
  (e: 'retry'): void;
}>();

const rowStatus = computed(() => props.status);
const progress = computed(() => Math.min(100, Math.max(0, Math.round(props.progress || 0))));
const verb = computed(() => props.verb || '处理');

function onClick() {
  // 整 cell 区域可点击：错误时弹错误详情
  if (rowStatus.value === 'error') onErrorClick();
}
function onErrorClick() {
  emit('show-error', props.errorMessage || '未知错误');
}
</script>

<style scoped>
.status-cell {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
  white-space: nowrap;
  cursor: default;
}
.status-cell.status-error {
  cursor: pointer;
}
.status-cell .text {
  color: #606266;
}
.status-cell.status-completed .text {
  color: #67c23a;
  font-weight: 600;
}
.status-cell.status-error .text {
  color: #f56c6c;
  font-weight: 600;
}

.dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #c0c4cc;
}
.pending-dot {
  background: #c0c4cc;
}

.progress-track {
  flex: 0 0 60px;
  height: 6px;
  background: #ebeef5;
  border-radius: 3px;
  overflow: hidden;
  position: relative;
}
.progress-fill {
  height: 100%;
  background: linear-gradient(90deg, #3b82f6 0%, #2563eb 100%);
  transition: width 0.2s ease-out;
  border-radius: 3px;
}
.progress-text {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
  color: #3b82f6;
  min-width: 36px;
  text-align: left;
}

.status-icon {
  font-size: 16px;
}
.completed-icon {
  color: #67c23a;
}
.error-icon {
  color: #f56c6c;
  cursor: pointer;
}
.error-icon:hover {
  color: #f89898;
}
</style>
