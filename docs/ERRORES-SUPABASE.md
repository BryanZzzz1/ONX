# Informes de errores de ONX (Supabase)

Opcional y **apagado por defecto**: la app pregunta una vez si la persona quiere enviar errores técnicos de forma anónima
(Ajustes → Herramientas y actualizaciones lo cambia cuando quiera). Con el envío apagado, cada aviso de error trae un botón
**Reportar** que manda solo ese error.

## Qué se envía

`platform` (android / windows / linux), `app_version`, `os` (p. ej. `Android 14`), `area` (musica, video, descargas, sesion,
actualizacion, app), `code` (mensaje normalizado), `message` (el mensaje ya limpiado, máx. 300 caracteres), `count` (veces
que se repitió), `device` (identificador aleatorio de la instalación; no es la cuenta) y `manual` (si la persona pulsó «Reportar»).

Antes de enviar se quitan direcciones web, correos, cookies/tokens, rutas con el nombre de usuario, textos entre «…» (títulos de canciones)
y cadenas largas parecidas a claves. Máximo 20 envíos por hora y por equipo.

## 1. Crear la tabla (una sola vez)

En **SQL Editor → New query** pega esto y pulsa **Run**:

```sql
create table if not exists public.onx_errors (
  id          uuid primary key default gen_random_uuid(),
  created_at  timestamptz not null default now(),
  platform    text not null check (platform in ('android','windows','linux','otro')),
  app_version text not null default '' check (length(app_version) <= 20),
  os          text not null default '' check (length(os) <= 40),
  area        text not null check (length(area) <= 20),
  code        text not null check (length(code) <= 80),
  message     text not null default '' check (length(message) <= 400),
  count       int  not null default 1 check (count between 1 and 1000),
  device      text not null default '' check (length(device) <= 32),
  manual      boolean not null default false
);

alter table public.onx_errors enable row level security;

-- La app (clave anon) solo puede ESCRIBIR; nadie puede leer desde fuera. Tú lees desde el panel de Supabase.
revoke all on public.onx_errors from anon, authenticated;
grant insert on public.onx_errors to anon, authenticated;
create policy "onx_errors_insert" on public.onx_errors
  for insert to anon, authenticated with check (true);

-- Reporte general: lo más frecuente de los últimos 30 días, por plataforma y versión
create or replace view public.onx_errores_resumen with (security_invoker = true) as
select platform, app_version, area, code,
       sum(count)               as veces,
       count(distinct device)   as equipos,
       max(created_at)          as ultimo
from public.onx_errors
where created_at > now() - interval '30 days'
group by platform, app_version, area, code
order by veces desc;
```

## 2. Ver el reporte

En **Table Editor** abre la vista `onx_errores_resumen` (o corre `select * from onx_errores_resumen limit 50;`).
Para ver el detalle de un error: `select * from onx_errors where code = '…' order by created_at desc;`.

## Limpieza

Para borrar lo antiguo: `delete from public.onx_errors where created_at < now() - interval '90 days';`
