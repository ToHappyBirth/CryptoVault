<template>
  <el-dialog
    v-model="visible"
    :title="title"
    class="cvault-dialog password-dialog"
    width="460px"
    :close-on-click-modal="false"
    :show-close="true"
    align-center
  >
    <!-- 自定义标题栏 -->
    <template #header>
      <div class="dlg-header">
        <el-icon class="dlg-header-icon"><Lock /></el-icon>
        <span>{{ title }}</span>
      </div>
    </template>

    <div class="dialog-content">
      <div class="field-block">
        <label class="field-label">{{ showFolderPassword ? '文件加密密码' : '加密密码' }}</label>
        <div class="field-row">
          <el-input
            v-model="filePassword"
            type="password"
            show-password
            placeholder="请输入加密密码"
            class="field-input"
            @input="onFilePwdChange"
          />
          <span class="pwd-strength" :class="fileStrengthClass">{{ fileStrengthText }}</span>
        </div>
      </div>

      <div v-if="showFolderPassword" class="field-block">
        <label class="field-label">文件夹密码</label>
        <div class="field-row">
          <el-input
            v-model="folderPassword"
            type="password"
            show-password
            placeholder="请输入文件夹密码"
            class="field-input"
            @input="onFolderPwdChange"
          />
          <span class="pwd-strength" :class="folderStrengthClass">{{ folderStrengthText }}</span>
        </div>
        <div class="field-hint">文件夹密码与文件密码可独立设置，留空时沿用文件密码</div>
      </div>

      <div class="remember-row">
        <el-checkbox v-model="rememberPassword">
          <span class="remember-text">设为常用密码</span>
          <span class="remember-hint">（下次加密自动沿用本次密码）</span>
        </el-checkbox>
      </div>
    </div>

    <template #footer>
      <div class="dialog-footer">
        <el-button @click="handleCancel">取消</el-button>
        <el-button type="primary" :disabled="!filePassword" @click="handleConfirm">确定</el-button>
      </div>
    </template>
  </el-dialog>
</template>

<script setup lang="ts">
import { ref, computed, watch } from 'vue';
import { Lock } from '@element-plus/icons-vue';

const props = defineProps<{
  modelValue: boolean;
  title: string;
  showFolderPassword?: boolean;
  // BUG 修复：父组件传入"上次密码"作为初始值，确保重启后密码仍显示在输入框中
  initialFilePassword?: string;
  initialFolderPassword?: string;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', value: boolean): void;
  (e: 'confirm', filePassword: string, folderPassword?: string, remember?: boolean): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (value) => emit('update:modelValue', value),
});

// 每次打开弹窗（modelValue 由 false→true）时，重置为父组件传入的初始值。
// 这样关闭程序后第二次打开时，能自动加载出"上次密码"。
const filePassword = ref('');
const folderPassword = ref('');
const fileStrength = ref(0);
const folderStrength = ref(0);
const rememberPassword = ref(true);

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      filePassword.value = props.initialFilePassword || '';
      folderPassword.value = props.initialFolderPassword || '';
      fileStrength.value = calcStrength(filePassword.value);
      folderStrength.value = calcStrength(folderPassword.value);
      rememberPassword.value = true;
    }
  }
);

function calcStrength(pwd: string): number {
  let score = 0;
  if (pwd.length >= 8) score += 30;
  if (pwd.length >= 12) score += 20;
  if (/[a-z]/.test(pwd) && /[A-Z]/.test(pwd)) score += 20;
  if (/[0-9]/.test(pwd)) score += 15;
  if (/[^a-zA-Z0-9]/.test(pwd)) score += 15;
  return Math.min(score, 100);
}

function strengthText(s: number): string {
  if (s < 30) return '弱';
  if (s < 70) return '中';
  return '强';
}

function strengthClass(s: number): string {
  if (s < 30) return 'weak';
  if (s < 70) return 'medium';
  return 'strong';
}

const fileStrengthText = computed(() => strengthText(fileStrength.value));
const fileStrengthClass = computed(() => strengthClass(fileStrength.value));
const folderStrengthText = computed(() => strengthText(folderStrength.value));
const folderStrengthClass = computed(() => strengthClass(folderStrength.value));

function onFilePwdChange() {
  fileStrength.value = calcStrength(filePassword.value);
}

function onFolderPwdChange() {
  folderStrength.value = calcStrength(folderPassword.value);
}

function handleCancel() {
  visible.value = false;
}

function handleConfirm() {
  if (!filePassword.value) {
    return;
  }
  emit(
    'confirm',
    filePassword.value,
    props.showFolderPassword ? folderPassword.value : undefined,
    rememberPassword.value
  );
  visible.value = false;
  // BUG #1 修复：当勾选"设为常用密码"时，输入框内显示密码，以便用户再次进入时仍能看到；
  // 不勾选时才清空。
  if (!rememberPassword.value) {
    filePassword.value = '';
    folderPassword.value = '';
    fileStrength.value = 0;
    folderStrength.value = 0;
  }
  rememberPassword.value = true;
}
</script>

<style>
/* ========== 通用 CVault 对话框样式（浅色/深色自适应） ========== */
.cvault-dialog .el-dialog {
  background: var(--cv-bg-card) !important;
  border-radius: 8px;
  overflow: hidden;
  box-shadow: 0 4px 20px var(--cv-shadow);
}

.cvault-dialog .el-dialog__header {
  padding: 14px 18px;
  margin-right: 0;
  background: var(--cv-bg-card);
  border-bottom: 1px solid var(--cv-border);
}

.cvault-dialog .el-dialog__headerbtn {
  top: 14px;
  right: 16px;
}

.cvault-dialog .el-dialog__headerbtn .el-dialog__close {
  color: var(--cv-text-secondary);
  font-size: 18px;
}

.cvault-dialog .el-dialog__headerbtn:hover .el-dialog__close {
  color: var(--cv-danger);
}

.cvault-dialog .el-dialog__body {
  background: var(--cv-bg-card);
  color: var(--cv-text-primary);
  padding: 20px 22px;
}

.cvault-dialog .el-dialog__footer {
  background: var(--cv-bg-card);
  padding: 12px 22px 16px;
  border-top: 1px solid var(--cv-border);
}

.cvault-dialog .dlg-header {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 15px;
  font-weight: 600;
  color: var(--cv-text-primary);
}

.cvault-dialog .dlg-header-icon {
  font-size: 17px;
  color: var(--cv-primary);
}

.cvault-dialog .dialog-content {
  padding: 0;
}

.cvault-dialog .field-block {
  margin-bottom: 18px;
}
.cvault-dialog .field-block:last-child {
  margin-bottom: 0;
}

.cvault-dialog .field-label {
  display: block;
  font-size: 13px;
  font-weight: 500;
  color: var(--cv-text-secondary);
  margin-bottom: 8px;
}

.cvault-dialog .field-row {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  width: 100%;
  gap: 10px;
}

.cvault-dialog .field-input {
  flex: 1;
}

.cvault-dialog .field-hint {
  font-size: 12px;
  color: var(--cv-text-placeholder);
  margin-top: 6px;
  padding-left: 2px;
}

.cvault-dialog :deep(.el-input__wrapper) {
  background: var(--cv-bg-input);
  box-shadow: 0 0 0 1px var(--cv-border-strong) inset !important;
  border-radius: 6px;
}

.cvault-dialog :deep(.el-input__wrapper:hover) {
  box-shadow: 0 0 0 1px var(--cv-primary) inset !important;
}

.cvault-dialog :deep(.el-input__wrapper.is-focus) {
  box-shadow: 0 0 0 1px var(--cv-primary) inset !important;
}

.cvault-dialog :deep(.el-input__inner) {
  color: var(--cv-text-primary);
  height: 32px;
  line-height: 32px;
}

.cvault-dialog :deep(.el-input__inner::placeholder) {
  color: var(--cv-text-placeholder);
}

.cvault-dialog .pwd-strength {
  flex: 0 0 36px;
  text-align: center;
  font-size: 12.5px;
  font-weight: 600;
  padding: 0;
  border-radius: 4px;
  background: var(--cv-bg-card);
  border: 1px solid var(--cv-border);
  color: var(--cv-text-secondary);
  height: 32px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

/* 密码强度指示 - 浅色主题 */
.cvault-dialog .pwd-strength.weak { color: #e25c5c; border-color: #f8c4c4; background: #fff5f5; }
.cvault-dialog .pwd-strength.medium { color: #d68a2a; border-color: #f5d9a8; background: #fff8ed; }
.cvault-dialog .pwd-strength.strong { color: #2e9b5b; border-color: #b9e6c8; background: #f1faf4; }

/* 密码强度指示 - 深色主题 */
html[data-theme="dark"] .cvault-dialog .pwd-strength.weak { color: #ff8080; border-color: #5a3030; background: #3a2020; }
html[data-theme="dark"] .cvault-dialog .pwd-strength.medium { color: #ffc04d; border-color: #5a4a20; background: #3a3020; }
html[data-theme="dark"] .cvault-dialog .pwd-strength.strong { color: #66dd88; border-color: #305038; background: #1e3328; }

.cvault-dialog .dialog-footer {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}

/* 记住密码行 - 浅色主题 */
.cvault-dialog .remember-row {
  margin-top: 4px;
  padding: 10px 12px;
  background: #f5f8ff;
  border: 1px solid #e1ebff;
  border-radius: 6px;
}

/* 记住密码行 - 深色主题 */
html[data-theme="dark"] .cvault-dialog .remember-row {
  background: #2a3040;
  border: 1px solid #3a4055;
}

.cvault-dialog .remember-text {
  font-size: 13px;
  font-weight: 500;
  color: var(--cv-text-primary);
}

.cvault-dialog .remember-hint {
  font-size: 12px;
  color: var(--cv-text-placeholder);
  margin-left: 4px;
}
</style>
