# Web de ONX

Página estática (un solo `index.html` + `assets/`), sin build ni dependencias.

## Publicar en Vercel
1. En Vercel: **Add New → Project** y elige el repositorio `BryanZzzz1/ONX`.
2. **Root Directory:** `web`. **Framework Preset:** *Other*. Build Command y Output Directory, vacíos.
3. Deploy. Cada push a la rama de producción vuelve a publicarla.

## Ver en local
Abre `web/index.html` en el navegador (solo la tipografía Inter necesita internet).

## Mantenimiento
- El distintivo de versión se actualiza solo desde la última release de GitHub; el texto del HTML es el respaldo sin conexión.
- Las capturas son reales y están en WebP (`assets/*.webp`); las mismas, en PNG, están en `docs/img/` para el README.
- Las 18 paletas del selector deben coincidir con las de la app (`ui/index.html`).
