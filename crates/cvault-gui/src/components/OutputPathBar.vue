<template>
  <div class="output-path-bar">
    <span class="bar-label">输出</span>
    <el-radio-group v-model="localMode" size="small" class="bar-mode">
      <el-radio-button value="source">源目录</el-radio-button>
      <el-radio-button value="custom">另存</el-radio-button>
    </el-radio-group>
    <div v-if="localMode === 'custom'" class="bar-custom">
      <span class="dir-text" :title="dir">{{ shortDir }}</span>
      <el-button link type="primary" size="small" @click="onPick">选择</el-button>
      <el-button link type="danger" size="small" v-if="dir" @click="onClear">清空</el-button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch } from 'vue';

const props = defineProps<{
  mode: 'source' | 'custom';
  dir: string;
  disabled?: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:mode', v: 'source' | 'custom'): void;
  (e: 'update:dir', v: string): void;
  (e: 'pick'): void;
}>();

const localMode = ref(props.mode);
const localDir = ref(props.dir);

watch(() => props.mode, v => (localMode.value = v));
watch(() => props.dir, v => (localDir.value = v));
watch(localMode, v => emit('update:mode', v));
watch(localDir, v => emit('update:dir', v));

const dir = computed(() => localDir.value);
const shortDir = computed(() => {
  const d = localDir.value || '';
  if (!d) return '未选择目录';
  if (d.length <= 30) return d;
  return '…' + d.slice(-30);
});

function onPick() { emit('pick'); }
function onClear() { emit('update:dir', ''); }
</script>

<style scoped>
.output-path-bar {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.bar-label {
  font-size: 12px;
  color: #909399;
}
.bar-mode :deep(.el-radio-button__inner) {
  padding: 4px 10px;
  font-size: 12.5px;
}
.bar-custom {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px;
  border: 1px solid #e4e7ed;
  border-radius: 4px;
  background: #fff;
  max-width: 280px;
}
.dir-text {
  font-size: 12px;
  color: #4a5560;
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>