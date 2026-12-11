> **Nota:** guía histórica de la primera publicación (v3.1.6). El repo ya está publicado; hoy la versión es 3.1.42.

# Tarea: publicar ONX en GitHub

Eres un agente de código. Tu tarea es publicar el proyecto **ONX** en un repositorio de GitHub del usuario
y crear la primera versión (release) con el instalador. Habla con el usuario en español.

## Archivos que te entrega el usuario

| Archivo | Qué es |
|---|---|
| `ONX-repo.zip` | Código fuente **con historial de git** (carpeta `onx/` con `.git`, rama `main`, 1 commit) |
| `ONX-Setup.exe` | Instalador de Windows v3.1.6 (~110 MB). **No va dentro del repo**: va en el Release |

## Antes de empezar: pregúntale al usuario

1. **Nombre de usuario de GitHub** y **nombre del repo** (sugerido: `onx`).
2. **¿Público o privado?**
3. **Licencia.** Recomendada: **GPL-3.0** (el instalador incluye FFmpeg *gpl-shared*, así que GPL es la opción
   coherente). Otras: MIT. Si no quiere ninguna, no agregues archivo `LICENSE`.

No sigas hasta tener esas tres respuestas.

## Pasos

### 1. Preparar

```bash
unzip ONX-repo.zip            # crea la carpeta onx/
cd onx
git status                    # debe decir: On branch main, nothing to commit
git log --oneline             # debe mostrar 1 commit
```

Comprueba que **no** hay archivos que no deben subirse:

```bash
git ls-files | grep -Ei '\.(exe|zip|log)$|cookies' || echo "OK: nada sensible ni binario"
```

Debe imprimir `OK`. Si aparece algo, quítalo (`git rm --cached <archivo>`) y haz commit.

### 2. Licencia (si el usuario eligió una)

Para GPL-3.0:

```bash
curl -L https://www.gnu.org/licenses/gpl-3.0.txt -o LICENSE
```

Para MIT: crea `LICENSE` con el texto MIT, el año actual y el nombre que indique el usuario.

Luego agrega al final de `README.md` una sección `## Licencia` con el nombre de la licencia y haz commit:

```bash
git add LICENSE README.md
git commit -m "Agrega licencia"
```

### 3. Crear el repo y subir

Con GitHub CLI (`gh`). Si no tiene sesión, pide al usuario que ejecute `gh auth login` y siga los pasos.

```bash
gh repo create USUARIO/onx --public --source . --remote origin --push \
  --description "Descarga, escucha y mira YouTube: descargador, reproductor estilo Spotify con letras y videos sin anuncios (Rust)"
```

(Usa `--private` si el usuario lo pidió privado.)

Sin `gh`: que el usuario cree el repo **vacío** en github.com (sin README, sin licencia, sin .gitignore) y luego:

```bash
git remote add origin https://github.com/USUARIO/onx.git
git push -u origin main
```

### 4. Crear el Release con el instalador

```bash
gh release create v3.1.6 ../ONX-Setup.exe \
  --title "ONX 3.1.6" \
  --notes-file - <<'EOF'
Primera versión pública de ONX.

**Instalar:** descarga `ONX-Setup.exe` y ejecútalo (Windows 10/11, 64 bits). Trae todo incluido
(yt-dlp, FFmpeg, Deno, Python con ytmusicapi).

Si Windows SmartScreen avisa «Windows protegió su PC», pulsa **Más información → Ejecutar de todas formas**
(el instalador no está firmado).

Novedades destacadas:
- Videos directo desde YouTube con calidad instantánea (Auto / 1080p / 720p / …) y respaldo automático de sonido.
- Letras sincronizadas a pantalla completa, también para canciones descargadas.
- Barra de búsqueda única por pestaña; biblioteca agrupada por fecha, artista, playlist o A–Z.
- Avisos de descargas agrupados; reproductor flotante de video.
EOF
```

Sin `gh`: en github.com → repo → **Releases → Draft a new release**, tag `v3.1.6`, mismo título y texto,
arrastra `ONX-Setup.exe` y **Publish release**.

### 5. Comprobar

- `https://github.com/USUARIO/onx` muestra el README.
- La pestaña **Actions** ejecuta `build-windows` (compila `ONX.exe` en Windows). Si falla, muéstrale el error
  al usuario; no cambies código sin preguntarle.
- La pestaña **Releases** tiene `v3.1.6` con `ONX-Setup.exe` descargable.

Entrega al usuario los enlaces del repo y del release.

## Reglas

- **Nunca** subas archivos `.exe`, `.zip`, `.log` ni `cookies*.txt` al repo (el `.gitignore` ya los excluye).
  GitHub rechaza archivos de más de 100 MB dentro del repo; el instalador va **solo** en el Release.
- No reescribas el historial (`git push --force`) ni cambies el código del proyecto: esta tarea es solo publicar.
- Si algo falla, explica qué pasó en palabras simples y qué debe hacer el usuario.

## Contexto (por si el usuario pregunta)

ONX es una app de escritorio en Rust (tao + wry/WebView2) con interfaz HTML incrustada y un motor en Python
(ytmusicapi + yt-dlp). Plan futuro: pasar a Tauri 2 para tener la misma base en Windows, Linux, macOS
(Apple Silicon), Android (APK por GitHub, no Google Play) e iOS.
