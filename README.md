# massmailer

**For AI agents:** this tool is explained in the skill format agents
understand well. Read [skill/massmailer/SKILL.md](skill/massmailer/SKILL.md).
You can install it as a skill or simply use it from here.

**For AI agents helping a user set massmailer up:** read
[skill/massmailer/setup/onboarding.md](skill/massmailer/setup/onboarding.md).

**Install** (no admin rights required):

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/schlingensiepen/massmailer/main/deploy/install.ps1 | iex
```

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/schlingensiepen/massmailer/main/deploy/install.sh | sh
```

Both verify the SHA-256 checksum of the download; running them again
updates an existing installation. Uninstall with `deploy/uninstall.ps1`
or `deploy/uninstall.sh` the same way.

---

A command-line tool for sending personalised bulk email. The body is a
Markdown, HTML or plain-text file with placeholders; the recipients come
from a CSV, XLSX, ODS or JSON list. Every message is put into a letterhead
(HTML and plain-text frame), prepared for email clients (CSS inlined,
images embedded, SVG converted to PNG, plain-text part derived), sent via
SMTP at a limited rate (e.g. Amazon SES) and recorded in a run folder.

It is meant for formal notices and press releases to a known list of
recipients, not for newsletters: there is no unsubscribe mechanism.

**Status:** early version (0.2). `check`, `columns`, `render`, `send`
(with `--dry-run`, `--limit`, `--redirect-to`, parallel SMTP
connections) and `bounces` (Amazon SES events via SNS/SQS) work.

## Quick start

```sh
massmailer columns -c mailing.json                 # column names of the list
massmailer render  -c mailing.json                 # .eml/.html/.txt per mail
massmailer send --dry-run -c account.json -c mailing.json
massmailer send --limit 5 --redirect-to me@example.org -c account.json -c mailing.json
massmailer send -c account.json -c mailing.json    # asks before sending
massmailer send --bounces-after 5 -c account.json -c mailing.json   # send, wait, fetch bounces
massmailer bounces -c account.json                 # next day: SES events into the run folders
```

Every run creates a folder (`run.state_dir`, default `massmailer-runs/`)
with a copy of all inputs and their SHA-256 (`inputs/`, `manifest.json`),
every mail as `.eml` (`mails/`) and a log (`log.jsonl`). Nothing is sent if
a single mail cannot be built.

See [`examples/pc-freunde-fulda/`](examples/pc-freunde-fulda/) for a
complete example (fictional club).

## Settings

Settings come from one or more JSON files (`-c`, later files win),
environment variables and the command line (`--set key=value`); the
command line wins over the environment, the environment over the files.
Relative paths are resolved against the file that contains them. Every key
can be set as an environment variable: `smtp.password` →
`MASSMAILER_SMTP_PASSWORD`. Keep secrets out of config files.

| Key | Meaning |
|---|---|
| `smtp.host`, `smtp.port`, `smtp.security` | e.g. `email-smtp.eu-central-1.amazonaws.com`, `587`, `starttls` (or `tls`) |
| `smtp.username`, `smtp.password` | credentials (environment or `--smtp-username`/`--smtp-password`) |
| `sending.rate_per_second` | send rate (default 1) |
| `sending.connections` | parallel SMTP connections (default 3, 1–10) |
| `sending.bounces_before`, `sending.bounces_after_minutes` | fetch bounces before sending / N minutes after (`--bounces-before`, `--bounces-after N`) |
| `bounces.purge` | also delete events of runs not in `run.state_dir` (`bounces --purge`, `send --purge-bounces`) |
| `sending.limit`, `sending.redirect_to` | only the first N mails; deliver all to one test address |
| `ses.configuration_set` | sets `X-SES-CONFIGURATION-SET`; `send` refuses to run without it when `smtp.host` is an `amazonaws.com` host or `aws.sqs_queue_url` is set |
| `ses.untracked` | `true` sends through SES without a configuration set anyway (events then match by address only) |
| `sender.address`, `sender.name` | `From` |
| `sender.reply_to` | `Reply-To` |
| `sender.on_behalf_of` | `From` becomes this address, `Sender` is `sender.address` |
| `letterhead.dir` | folder with `layout.html` and optional `layout.txt`, both with `{{ content }}`; without it, HTML is sent as it is and text as plain mail |
| `message.body` | `.md`, `.html` or `.txt` file or URL |
| `message.subject` | subject, with placeholders |
| `message.preheader` | hidden preview text |
| `message.text` | own plain-text version instead of the derived one |
| `message.placeholders` | `false` takes the body literally |
| `message.images` | `embed` (default), `embed_and_attach` (embedded and, once more, as regular attachments) or `link` |
| `message.parts` | `both` (default) or `text` |
| `message.to`, `message.cc`, `message.bcc` | fixed addresses for every mail |
| `message.attachments`, `message.attachment_column`, `message.attachment_dir` | attachments for all and per row |
| `message.max_mail_size_mb` | size limit per mail (default 5, at most 40) |
| `recipients.source` | `.csv`, `.xlsx`, `.ods` or `.json` file or URL |
| `recipients.to_columns`, `cc_columns`, `bcc_columns` | address columns; a cell may hold several addresses separated by `;` |
| `recipients.skip_column` | rows with `nein`, `no`, `false` or `0` there are skipped |
| `recipients.sheet`, `recipients.csv.delimiter` | sheet name; CSV delimiter (default: detected) |
| `run.state_dir` | where run folders are created; `bounces` matches events against the runs there |
| `aws.sqs_queue_url`, `aws.region` | SQS queue fed by the configuration set's SNS topic; region optional if the URL host is `sqs.<region>.amazonaws.com` |
| `aws.access_key_id`, `aws.secret_access_key` | IAM user that may read and delete from that queue (environment `MASSMAILER_AWS_…` or `--aws-access-key-id`/`--aws-secret-access-key`) |

Placeholders use [MiniJinja](https://docs.rs/minijinja) syntax
(`{{ Vorname }}`, `{% if … %}`); field names are the column headers. Values
are escaped for the body format. The letterhead and an HTML body include
their CSS with `<link rel="stylesheet">` or `<style>`; it is inlined.

## Amazon SES notes

- Set `ses.configuration_set` so that SES publishes bounce and complaint
  events for the configuration set.
- SES replaces the `Message-ID` header with its own. `bounces` matches
  events by the message tags massmailer sets (`X-SES-MESSAGE-TAGS:
  massmailer-run=…, massmailer-mail=…`); only events without these tags
  fall back to the recipient address. An event tagged with a run that is
  not in `run.state_dir` belongs to another state dir and stays in the
  queue. The `message_id` in `log.jsonl` is not what SES delivers.
- Keep `sending.rate_per_second` well below the account's maximum send
  rate.

## Build from source

```sh
cargo build --release
```

## License

Licensed under the Apache License, Version 2.0 ([LICENSE](LICENSE)).
