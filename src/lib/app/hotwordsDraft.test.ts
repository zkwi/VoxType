import { describe, expect, it } from "vitest";
import { syncMultilineDraft } from "./autoHotwordsController.svelte";

describe("HotwordsSection multiline draft synchronization", () => {
  it("preserves in-progress trailing newlines, blank lines, and spaces while normalized items match", () => {
    // 刚输入回车准备写下一行
    expect(syncMultilineDraft("VoxType\n", ["VoxType"])).toBe("VoxType\n");
    // 删完中间一行后留下的空行不应把光标弹回末尾
    expect(syncMultilineDraft("VoxType\n\n豆包", ["VoxType", "豆包"])).toBe("VoxType\n\n豆包");
    // 输入词组中的尾随空格不应被吞掉
    expect(syncMultilineDraft("VoxType \n  豆包  ", ["VoxType", "豆包"])).toBe("VoxType \n  豆包  ");
  });

  it("syncs draft when external state changes on load, tidy, clear, or candidate apply", () => {
    // 配置加载
    expect(syncMultilineDraft("", ["VoxType", "豆包"])).toBe("VoxType\n豆包");
    // 整理去重后外部数组变化
    expect(syncMultilineDraft("VoxType\nvoxtype", ["VoxType"])).toBe("VoxType");
    // 清空
    expect(syncMultilineDraft("VoxType\n豆包", [])).toBe("");
    // 应用候选热词
    expect(syncMultilineDraft("VoxType\n", ["VoxType", "DeepSeek"])).toBe("VoxType\nDeepSeek");
    // 放弃未保存修改恢复旧列表
    expect(syncMultilineDraft("VoxType\n临时词", ["VoxType"])).toBe("VoxType");
  });
});
