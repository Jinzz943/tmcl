export default {
  "*.{ts,tsx,js,jsx,mjs,cjs,css,json,md}": ["prettier --write"],
  "src/**/*.{ts,tsx}": () => "pnpm typecheck",
};
