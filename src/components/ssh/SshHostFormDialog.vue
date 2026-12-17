<script setup lang="ts">
import { Connection } from '@element-plus/icons-vue';

defineProps<{
  visible: boolean;
  hostForm: {
    id?: string;
    name: string;
    host: string;
    port: number;
    username: string;
    authType: string;
    identityFile: string;
    password?: string;
    defaultRemoteDir: string;
    postDeployCmd: string;
    excludeText: string;
    tagsText: string;
  };
  quickParseInput: string;
}>();

defineEmits<{
  (e: 'update:visible', val: boolean): void;
  (e: 'update:quickParseInput', val: string): void;
  (e: 'apply-quick-parse'): void;
  (e: 'save', connectAfter: boolean): void;
}>();
</script>

<template>
  <el-dialog
    :model-value="visible"
    :title="hostForm.id ? '编辑 SSH 主机' : '手动添加 SSH 主机'"
    width="540px"
    append-to-body
    destroy-on-close
    @update:model-value="$emit('update:visible', $event)"
  >
    <div class="space-y-3">
      <div class="rounded-xl bg-slate-50 border border-slate-200/80 p-2.5 space-y-1.5">
        <label class="block text-[11.5px] font-medium text-slate-600">
          快捷粘贴连接串自动填充（可选）
        </label>
        <div class="flex gap-2">
          <el-input
            :model-value="quickParseInput"
            size="small"
            placeholder="例如：ssh -p 2222 ubuntu@10.0.1.88 -i ~/.ssh/id_ed25519"
            @update:model-value="$emit('update:quickParseInput', $event)"
            @keyup.enter="$emit('apply-quick-parse')"
          />
          <el-button size="small" plain @click="$emit('apply-quick-parse')">解析填入</el-button>
        </div>
      </div>

      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">主机别名</label>
          <el-input v-model="hostForm.name" placeholder="例如：prod-hk-01" />
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">标签（逗号分隔）</label>
          <el-input v-model="hostForm.tagsText" placeholder="prod, hk, docker" />
        </div>
      </div>
      <div class="grid grid-cols-3 gap-3">
        <div class="col-span-2">
          <label class="block text-xs font-medium text-slate-600 mb-1">主机地址 (IP / 域名 / Host)</label>
          <el-input v-model="hostForm.host" placeholder="10.0.1.88 或 my-server.com" />
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">端口</label>
          <el-input-number v-model="hostForm.port" :min="1" :max="65535" class="w-full" />
        </div>
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">用户名</label>
          <el-input v-model="hostForm.username" placeholder="root / ubuntu / deploy" />
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">认证方式</label>
          <el-select v-model="hostForm.authType" class="w-full">
            <el-option label="SSH 私钥文件" value="key" />
            <el-option label="ssh-agent 免密" value="agent" />
            <el-option label="~/.ssh/config 托管" value="config" />
            <el-option label="密码登录（仅本次会话内存）" value="password" />
          </el-select>
        </div>
      </div>
      <div v-if="hostForm.authType === 'key'">
        <label class="block text-xs font-medium text-slate-600 mb-1">私钥路径（仅存路径，不上传私钥内容）</label>
        <el-input v-model="hostForm.identityFile" placeholder="~/.ssh/id_ed25519" />
      </div>
      <div>
        <label class="block text-xs font-medium text-slate-600 mb-1">
          SSH 密码（可选，仅暂存本次会话内存，绝不写入 localStorage 或命令行参数）
        </label>
        <el-input
          v-model="hostForm.password"
          type="password"
          show-password
          autocomplete="new-password"
          placeholder="密钥免密时可留空；需密码认证时填写"
        />
      </div>
      <div>
        <label class="block text-xs font-medium text-slate-600 mb-1">默认远程部署目录</label>
        <el-input v-model="hostForm.defaultRemoteDir" placeholder="/opt/apps/my-project" />
      </div>
      <div>
        <label class="block text-xs font-medium text-slate-600 mb-1">默认部署后命令（可选）</label>
        <el-input v-model="hostForm.postDeployCmd" placeholder="例如：docker compose up -d --build" />
      </div>
      <div>
        <label class="block text-xs font-medium text-slate-600 mb-1">默认同步排除项</label>
        <el-input v-model="hostForm.excludeText" placeholder="node_modules, .git, target" />
      </div>
    </div>
    <template #footer>
      <div class="flex justify-end gap-2">
        <el-button @click="$emit('update:visible', false)">取消</el-button>
        <el-button plain @click="$emit('save', false)">仅保存主机</el-button>
        <el-button type="primary" :icon="Connection" @click="$emit('save', true)">保存并连接终端</el-button>
      </div>
    </template>
  </el-dialog>
</template>
