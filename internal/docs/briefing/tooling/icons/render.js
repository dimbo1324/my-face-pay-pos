// -----------
// entry point
// -----------
const fs = require("fs");
const path = require("path");
const sharp = require("sharp");
const [, , outDir, strokeWidth, ...names] = process.argv;
const icons = path.join(__dirname, "node_modules/lucide-static/icons");
const white = (svg) =>
  svg.replace(/stroke="currentColor"/g, 'stroke="#ffffff"').replace(/stroke-width="[0-9.]+"/g, `stroke-width="${strokeWidth}"`)
    .replace(/width="24"/, 'width="512"').replace(/height="24"/, 'height="512"');
fs.mkdirSync(outDir, { recursive: true });
Promise.all(names.map((name) =>
  sharp(Buffer.from(white(fs.readFileSync(path.join(icons, `${name}.svg`), "utf8"))), { density: 1536 })
    .resize(512, 512).png().toFile(path.join(outDir, `${name}.png`))
)).then(() => console.log("rendered", names.length));
