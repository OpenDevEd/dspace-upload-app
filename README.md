# dspace-upload-app

A desktop app (planned) for uploading documents and their metadata to a DSpace 7+ repository through its REST API, designed for institutions digitising large collections over slow connections. Started for the Université du Burundi's repository (DSpace 10), as part of OpenDevEd/OpenScholar's work with African institutional repositories.

Status: early. Only the example scripts below exist so far.

## Examples

`examples/dspace-api.py` is a small Python client: it logs in with a password and reports what the account may do (read-only).

```
examples/dspace-api.py check        # who am I, groups, site rights, collections I can submit to or administer
examples/dspace-api.py get PATH     # GET one API path (e.g. /core/collections) and print the JSON
examples/dspace-api.py --creds FILE check
```

Credentials go in `.credentials.json` (gitignored, mode 600):

```json
{"base": "https://your-repository.example.org/server/api",
 "user": "user@example.org",
 "password_file": "/path/to/password.txt"}
```

`password_file` is relative to the credentials file, or absolute; `"password": "..."` works too.

### DSpace REST login, in short

1. `GET /server/api/authn/status` returns a CSRF token (`DSPACE-XSRF-TOKEN` header plus cookie).
2. `POST /server/api/authn/login` with form fields `user`, `password` and header `X-XSRF-TOKEN` returns `Authorization: Bearer <JWT>` (about 30 minutes).
3. Send the bearer token on every request, and `X-XSRF-TOKEN` on writes; a refreshed token in any response replaces the old one.

### Testing against the public demo

https://demo.dspace.org (DSpace 10.x) and https://sandbox.dspace.org (11.x) are public and reset regularly. Their published accounts use the password `dspace`: `dspacedemo+submit@gmail.com` (submitter) and `dspacedemo+admin@gmail.com` (administrator). Use a separate credentials file, e.g. `.credentials-demo.json` with `"base": "https://demo.dspace.org/server/api"`.
