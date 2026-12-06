{{- define "noroshi.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "noroshi.fullname" -}}
{{- if .Values.fullnameOverride }}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- $name := default .Chart.Name .Values.nameOverride }}
{{- if contains $name .Release.Name }}
{{- .Release.Name | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" }}
{{- end }}
{{- end }}
{{- end }}

{{- define "noroshi.selectorLabels" -}}
app.kubernetes.io/name: {{ include "noroshi.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "noroshi.labels" -}}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" | trunc 63 | trimSuffix "-" }}
{{ include "noroshi.selectorLabels" . }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "noroshi.claimName" -}}
{{- .Values.persistence.existingClaim | default (include "noroshi.fullname" .) }}
{{- end }}

{{- /* config.toml: the values' config, then [state] and [web] set by the chart */}}
{{- define "noroshi.config" -}}
{{- trim .Values.config }}

[state]
dir = "/var/lib/noroshi"

[web]
listen = "127.0.0.1:{{ int .Values.web.port }}"
history = {{ int .Values.web.history }}
{{- end }}
