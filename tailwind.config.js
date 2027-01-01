/** @type {import('tailwindcss').Config} */
export default {
  darkMode: "class",
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        mo: {
          navy: "#1e3343",
          "navy-dark": "#172833",
          "navy-light": "#2d4959",
          gold: "#77c7bd",
          "gold-light": "#abe3db",
          "gold-pale": "#eff8f7",
          slate: "#334155",
        },
      },
      fontFamily: {
        sans: [
          "Segoe UI",
          "Inter",
          "system-ui",
          "-apple-system",
          "BlinkMacSystemFont",
          "sans-serif",
        ],
        mono: ["Cascadia Code", "Consolas", "ui-monospace", "monospace"],
      },
    },
  },
  plugins: [],
};
