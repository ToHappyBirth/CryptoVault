<template>
  <div
    class="drop-zone"
    :class="{ 'drop-active': isDragging }"
    @drop.prevent="onDrop"
    @dragover.prevent="isDragging = true"
    @dragleave.prevent="isDragging = false"
  >
    <el-icon :size="48"><UploadFilled /></el-icon>
    <p>拖拽文件或文件夹到此处</p>
    <p class="sub-text">支持 .zst 加密文件自动识别</p>
    <el-button type="primary" @click="openFileDialog" style="margin-top: 12px;">选择文件</el-button>
    <input ref="fileInput" type="file" multiple style="display: none" @change="onFileInput" />
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { UploadFilled } from "@element-plus/icons-vue";

const isDragging = ref(false);

const emit = defineEmits<{
  (e: "files-selected", files: { name: string; path: string; size: number }[]): void;
}>();

const fileInput = ref<HTMLInputElement>();

function openFileDialog() {
  fileInput.value?.click();
}

async function onDrop(e: DragEvent) {
  if (!e.dataTransfer?.files) return;
  const files = Array.from(e.dataTransfer.files).map((f) => ({
    name: f.name,
    path: (f as any).path || f.name,
    size: f.size,
  }));
  emit("files-selected", files);
}

function onFileInput(e: Event) {
  const target = e.target as HTMLInputElement;
  if (!target.files) return;
  const files = Array.from(target.files).map((f) => ({
    name: f.name,
    path: (f as any).path || f.name,
    size: f.size,
  }));
  emit("files-selected", files);
}
</script>

<style scoped>
.drop-zone {
  border: 2px dashed #409eff;
  border-radius: 12px;
  padding: 48px;
  text-align: center;
  transition: all 0.3s;
  color: #909399;
}
.drop-zone.drop-active {
  border-color: #67c23a;
  background: rgba(103, 194, 58, 0.05);
  color: #67c23a;
}
.drop-zone p { margin-top: 8px; }
.sub-text { font-size: 12px; opacity: 0.7; }
</style>
