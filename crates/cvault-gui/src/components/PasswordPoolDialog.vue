<template>
  <el-dialog
    v-model="visible"
    class="cvault-dialog password-pool-dialog"
    width="580px"
    :close-on-click-modal="false"
    :show-close="true"
    align-center
  >
    <template #header>
      <div class="dlg-header">
        <el-icon class="dlg-header-icon"><Key /></el-icon>
        <span>密码池</span>
        <span class="dlg-subtitle">用于解密时按顺序尝试 · 仅本地存储</span>
      </div>
    </template>

    <div class="dialog-content">
      <!-- 添加密码：使用 placeholder 提示，删除「添加新密码」文字 -->
      <div class="add-section">
        <div class="add-row">
          <div class="field-row">
            <el-input
              v-model="newPassword"
              type="password"
              show-password
              placeholder="请输入要添加的密码"
              class="pwd-input"
              @keyup.enter="addPassword"
            />
            <el-input
              v-model="newLabel"
              placeholder="备注（可选）"
              class="lbl-input"
              @keyup.enter="addPassword"
            />
          </div>
          <el-button class="add-btn" type="primary" :disabled="!newPassword" @click="addPassword">
            添加
          </el-button>
        </div>
      </div>

      <!-- 密码列表 -->
      <div class="list-section">
        <div class="list-header">
          <span class="list-title">已保存的密码（{{ passwordPool.passwords.length }}）</span>
          <div class="list-actions">
            <el-button
              v-if="passwordPool.passwords.length > 0"
              link
              :type="revealed ? 'primary' : 'default'"
              @click="revealed = !revealed"
            >
              <el-icon><View v-if="!revealed" /><Hide v-else /></el-icon>
              <span>{{ revealed ? '隐藏全部' : '查看全部' }}</span>
            </el-button>
            <el-button link type="primary" @click="importPool">导入</el-button>
            <el-button link type="primary" @click="exportPool" :disabled="passwordPool.passwords.length === 0">导出</el-button>
            <el-button v-if="passwordPool.passwords.length > 0" link type="danger" @click="clearAll">全部移除</el-button>
          </div>
        </div>
        <div class="table-wrap">
          <el-table :data="passwordPool.passwords" style="width: 100%" max-height="320" empty-text="尚未保存任何密码">
            <el-table-column label="密码" min-width="220" show-overflow-tooltip>
              <template #default="{ row }">
                <span class="pwd-cell" :class="{ 'is-plain': revealed }">{{ revealed ? row.password : '••••••••••' }}</span>
                <span class="pwd-len">{{ row.password.length }} 位</span>
              </template>
            </el-table-column>
            <el-table-column label="备注" min-width="140" show-overflow-tooltip>
              <template #default="{ row }">
                <span v-if="row.label" class="lbl-tag">{{ row.label }}</span>
                <span v-else class="muted">—</span>
              </template>
            </el-table-column>
            <el-table-column label="操作" width="140" align="center">
              <template #default="{ row }">
                <el-button type="primary" size="small" link @click="copyPassword(row.password)">
                  复制
                </el-button>
                <el-button type="danger" size="small" link @click="removePassword(row.id)">
                  移除
                </el-button>
              </template>
            </el-table-column>
          </el-table>
        </div>
      </div>
    </div>
  </el-dialog>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue';
import { Key, View, Hide } from '@element-plus/icons-vue';
import { usePasswordPool, parsePasswordPoolVault, serializePasswordPoolVault, encryptText, decryptText } from '../stores/passwordPool';
import { pickFiles, pickSaveFile } from '../utils/dialog';
import { readTextFile, writeTextFile } from '@tauri-apps/plugin-fs';
import { ElMessage } from 'element-plus';

const props = defineProps<{
  modelValue: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', value: boolean): void;
}>();

const passwordPool = usePasswordPool();
const newPassword = ref('');
const newLabel = ref('');
const revealed = ref(false);

const visible = computed({
  get: () => props.modelValue,
  set: (value) => emit('update:modelValue', value),
});

function addPassword() {
  if (!newPassword.value) return;
  const ok = passwordPool.addPassword(newPassword.value, newLabel.value || undefined);
  if (ok) {
    ElMessage.success('密码已添加');
  } else {
    ElMessage.warning('该密码已存在');
  }
  newPassword.value = '';
  newLabel.value = '';
}

function removePassword(id: string) {
  passwordPool.removePassword(id);
}

function clearAll() {
  passwordPool.clearAll();
}

async function importPool() {
  try {
    const filePaths = await pickFiles('导入密码池', [{ name: 'Vault 密码库', extensions: ['vault'] }]);
    if (!filePaths.length) return;

    const encryptedText = await readTextFile(filePaths[0]);
    let yamlText: string;
    try {
      yamlText = await decryptText(encryptedText);
    } catch (decryptError) {
      // 如果解密失败，尝试作为明文YAML导入（兼容未加密文件）
      yamlText = encryptedText;
    }
    
    const imported = parsePasswordPoolVault(yamlText);
    if (!imported.length) {
      ElMessage.warning('导入文件为空或不是有效的 vault YAML 格式');
      return;
    }

    let added = 0;
    for (const entry of imported) {
      if (passwordPool.addPassword(entry.password, entry.label)) {
        added += 1;
      }
    }

    if (added === 0) {
      ElMessage.info('导入的密码已全部存在于当前密码池');
    } else {
      ElMessage.success(`已导入 ${added} 个密码` + (added < imported.length ? `，跳过 ${imported.length - added} 个重复项` : ''));
    }
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : '导入失败');
  }
}

async function exportPool() {
  try {
    if (passwordPool.passwords.length === 0) {
      ElMessage.warning('当前密码池为空，无法导出');
      return;
    }

    const target = await pickSaveFile('导出密码池', [{ name: 'Vault 密码库', extensions: ['vault'] }]);
    if (!target) return;

    const yamlText = serializePasswordPoolVault(passwordPool.passwords);
    const encryptedText = await encryptText(yamlText);
    await writeTextFile(target, encryptedText);
    ElMessage.success(`已导出 ${passwordPool.passwords.length} 个密码到 ${target}`);
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : '导出失败');
  }
}

async function copyPassword(pwd: string) {
  try {
    await navigator.clipboard.writeText(pwd);
    ElMessage.success('密码已复制');
  } catch {
    ElMessage.warning('复制失败');
  }
}
</script>

<style>
/* ========== 密码池对话框样式（浅色/深色自适应） ========== */

/* 深色主题 - Element Plus CSS 变量覆盖 */
html[data-theme="dark"] .password-pool-dialog {
  --el-bg-color: #2a2a2e;
  --el-bg-color-overlay: #2a2a2e;
  --el-fill-color-blank: #2a2a2e;
  --el-table-bg-color: #2a2a2e;
  --el-tr-bg-color: #2a2a2e;
  --el-header-bg-color: #35363a;
  --el-header-text-color: #e0e0e0;
  --el-text-color-primary: #e0e0e0;
  --el-text-color-regular: #c0c0c0;
  --el-text-color-secondary: #9aa0a6;
  --el-border-color: #44454a;
  --el-border-color-light: #3a3b3f;
  --el-border-color-lighter: #35363a;
  --el-mask-color: rgba(0, 0, 0, 0.5);
  --el-fill-color: #35363a;
  --el-fill-color-light: #303134;
  --el-fill-color-lighter: #2a2a2e;
  --el-color-primary: #a8c7fa;
  --el-color-danger: #f28b82;
}

html[data-theme="dark"] .password-pool-dialog .el-dialog {
  background: var(--cv-bg-card) !important;
  border: 1px solid var(--cv-border);
}

html[data-theme="dark"] .password-pool-dialog .el-dialog__header {
  border-bottom: 1px solid var(--cv-border);
}

html[data-theme="dark"] .password-pool-dialog .el-dialog__title,
html[data-theme="dark"] .password-pool-dialog .el-dialog__headerbtn .el-dialog__close {
  color: var(--cv-text-primary);
}

html[data-theme="dark"] .password-pool-dialog .el-dialog__body {
  color: var(--cv-text-primary);
}

.add-section {
  margin-bottom: 14px;
  padding-bottom: 14px;
  border-bottom: 1px dashed var(--cv-border);
}

.add-row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.add-row .field-row {
  flex: 1;
  display: flex;
  gap: 10px;
}

.pwd-input {
  flex: 1.4;
}

.lbl-input {
  flex: 1;
}

.add-btn {
  flex-shrink: 0;
}

.list-section .list-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
}

.list-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--cv-text-secondary);
}

.list-actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.dlg-subtitle {
  font-size: 12px;
  color: var(--cv-text-placeholder);
  font-weight: 400;
  margin-left: auto;
  padding-right: 24px;
}

.table-wrap {
  border: 1px solid var(--cv-border);
  border-radius: 6px;
  overflow: hidden;
}

/* 输入框 - 浅色/深色自适应 */
:deep(.el-input__wrapper) {
  background: var(--cv-bg-input);
  box-shadow: 0 0 0 1px var(--cv-border-strong) inset !important;
  border-radius: 6px;
}

:deep(.el-input__wrapper:hover),
:deep(.el-input__wrapper.is-focus) {
  box-shadow: 0 0 0 1px var(--cv-primary) inset !important;
}

:deep(.el-input__inner) {
  color: var(--cv-text-primary);
  height: 32px;
  line-height: 32px;
}

:deep(.el-input__inner::placeholder) {
  color: var(--cv-text-placeholder);
}

/* 内嵌表格 - 浅色主题 */
:deep(.el-table) {
  background: var(--cv-bg-card);
  color: var(--cv-text-primary);
  border-radius: 6px;
  overflow: hidden;
}

:deep(.el-table th.el-table__cell) {
  background: #E8E8E8;
  color: var(--cv-text-primary);
  border-color: var(--cv-border);
  font-weight: 600;
}

:deep(.el-table td.el-table__cell) {
  background: var(--cv-bg-card);
  color: var(--cv-text-primary);
  border-color: var(--cv-border);
}

:deep(.el-table--striped .el-table__body tr.el-table__row--striped td) {
  background: #f0f0f0;
}

:deep(.el-table--enable-row-hover .el-table__body tr:hover > td) {
  background: var(--cv-bg-row-hover) !important;
}

/* 内嵌表格 - 深色主题 */
html[data-theme="dark"] .password-pool-dialog :deep(.el-table),
html[data-theme="dark"] .password-pool-dialog :deep(.el-table__inner-wrapper),
html[data-theme="dark"] .password-pool-dialog :deep(.el-table__header-wrapper),
html[data-theme="dark"] .password-pool-dialog :deep(.el-table__body-wrapper),
html[data-theme="dark"] .password-pool-dialog :deep(.el-table__empty-block),
html[data-theme="dark"] .password-pool-dialog :deep(.el-table__empty-text),
html[data-theme="dark"] .password-pool-dialog :deep(.el-scrollbar),
html[data-theme="dark"] .password-pool-dialog :deep(.el-scrollbar__wrap) {
  background: var(--cv-bg-card) !important;
  color: var(--cv-text-primary);
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table th.el-table__cell) {
  background: #35363a;
  color: var(--cv-text-primary);
  border-color: var(--cv-border);
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table td.el-table__cell) {
  background: var(--cv-bg-card);
  color: var(--cv-text-primary);
  border-color: var(--cv-border);
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table--striped .el-table__body tr.el-table__row--striped td) {
  background: #303134;
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table--enable-row-hover .el-table__body tr:hover > td) {
  background: var(--cv-bg-row-hover) !important;
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table .cell) {
  color: var(--cv-text-primary);
}

html[data-theme="dark"] .password-pool-dialog :deep(.el-table__expanded-cell) {
  background: var(--cv-bg-card);
}

/* 密码单元格 */
.pwd-cell {
  font-family: ui-monospace, Menlo, Consolas, monospace;
  font-size: 14px;
  letter-spacing: 1px;
  color: var(--cv-text-primary);
  margin-right: 8px;
}

.pwd-cell.is-plain {
  color: var(--cv-primary);
  font-weight: 600;
}

/* 密码长度标签 - 浅色主题 */
.pwd-len {
  font-size: 12px;
  color: #606266;
  background: #f0f2f5;
  padding: 1px 8px;
  border-radius: 4px;
}

/* 密码长度标签 - 深色主题 */
html[data-theme="dark"] .password-pool-dialog .pwd-len {
  color: var(--cv-text-secondary);
  background: #35363a;
}

/* 备注标签 - 浅色主题 */
.lbl-tag {
  background: #eef4ff;
  color: #3b82f6;
  padding: 2px 8px;
  border-radius: 4px;
  font-size: 12px;
  font-weight: 500;
}

/* 备注标签 - 深色主题 */
html[data-theme="dark"] .password-pool-dialog .lbl-tag {
  background: #2a3a5a;
  color: var(--cv-primary);
}

.muted {
  color: var(--cv-text-placeholder);
}
</style>