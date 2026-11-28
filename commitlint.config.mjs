export default {
  extends: ["@commitlint/config-conventional"],
  rules: {
    "type-enum": [
      2,
      "always",
      [
        "feat",
        "fix",
        "docs",
        "style",
        "refactor",
        "perf",
        "test",
        "build",
        "ci",
        "chore",
        "revert",
      ],
    ],
    // 允许中文或英文首字母大小写描述，放宽 subject-case 以兼容中英文混排
    "subject-case": [0],
    "header-max-length": [2, "always", 100],
  },
};
