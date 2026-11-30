export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        surface: {
          900: "#0b0d12",
          800: "#12151e",
          700: "#1a1f2c",
          600: "#242b3d",
        },
      },
    },
  },
  plugins: [],
};
