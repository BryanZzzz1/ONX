# Cuentas de ONX con Supabase

ONX guarda en la nube (si inicias sesión) tus **me gusta, playlists y artistas**, tus **ajustes y colores** y tu
**historial** (escuchado, videos vistos y por dónde ibas). Todo sigue funcionando sin cuenta; la nube solo suma.

## 1. Crear el proyecto (gratis)

1. Entra a <https://supabase.com> → **New project** (cualquier nombre y región; guarda la contraseña de la base).
2. Cuando termine de crearse, ve a **Project Settings → API** y copia:
   - **Project URL** (algo como `https://abcdxyz.supabase.co`)
   - **anon public key** (la clave larga que dice *anon*, *public*). Es pública por diseño: no pasa nada si queda en la app.
   - ⚠️ **No** copies la `service_role`: esa nunca va en la app.

## 2. Crear la tabla y la seguridad

En **SQL Editor → New query** pega esto y pulsa **Run**:

```sql
create table if not exists public.onx_data (
  user_id    uuid not null default auth.uid() references auth.users(id) on delete cascade,
  key        text not null,
  value      jsonb not null,
  updated_at timestamptz not null default now(),
  primary key (user_id, key)
);

alter table public.onx_data enable row level security;

-- Cada persona solo ve y cambia sus propias filas
create policy "onx_own_rows" on public.onx_data
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);
```

## 3. Correo y contraseña

**Authentication → Providers → Email** ya viene activo. Para que la gente pueda entrar apenas se registra,
desactiva **Confirm email** (si lo dejas activo, el registro manda un correo y hay que abrirlo antes de entrar).
Para recuperar la contraseña, los correos de Supabase funcionan, pero el plan gratis limita los envíos por hora;
más adelante conviene conectar tu propio servidor de correo (SMTP).

## 4. Entrar con Google (opcional, solo Android)

1. En <https://console.cloud.google.com> crea un proyecto → **APIs y servicios → Pantalla de consentimiento** (externo)
   → **Credenciales → Crear ID de cliente de OAuth → Aplicación web**.
2. En *URI de redirección autorizados* pon: `https://TU-PROYECTO.supabase.co/auth/v1/callback`
3. En Supabase: **Authentication → Providers → Google** → activa y pega el *Client ID* y el *Client secret*.
4. En Supabase: **Authentication → URL Configuration → Redirect URLs** → agrega `onx://auth`.

## 5. Conectar la app

En `ui/index.html`, busca `const CFG = { url: "", key: "" }` y pon tu URL y tu clave *anon*. Compila de nuevo.
Si quedan vacías, la sección «Cuenta ONX» de Ajustes avisa que las cuentas no están activas.

## Cómo se sincroniza

- Se guardan tres bloques por cuenta: `col` (me gusta, playlists, artistas), `prefs` (ajustes y colores) y `hist` (historial).
- Al abrir la app, al ocultarla y cada ~25 s si hay cambios, se compara con la nube:
  si solo cambió un lado, se copia; si cambiaron los dos, se **unen** (nada se pierde).
- Limitación conocida: si quitas algo en un equipo y en el otro lo tocas a la vez, puede volver a aparecer.

## Entrar con Google en Windows

En **Authentication → URL Configuration → Redirect URLs** agrega también:

```
http://127.0.0.1:47831/auth-cb
```

La versión de Windows abre el navegador, Google devuelve a esa dirección local y ONX recoge la sesión. Si el puerto 47831 está ocupado, ONX usa otro y este inicio no funcionará hasta liberarlo.
