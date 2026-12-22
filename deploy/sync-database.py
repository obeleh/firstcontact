"""Run on the K3s host after CloudNativePG provisions the First Contact database."""
import json
import subprocess


def read(name, key):
    result = subprocess.run(
        ["sudo", "-n", "kubectl", "-n", "firstcontact-db", "get", "secret", name,
         "-o", "jsonpath={.data." + key + "}"],
        capture_output=True, check=True,
    )
    if not result.stdout:
        raise SystemExit("Missing database configuration")
    return result.stdout.decode()


secret = dict(apiVersion="v1", kind="Secret",
              metadata=dict(name="accounts-client", namespace="firstcontact"),
              data={"PGPASSWORD": read("accounts-app", "password"), "ca.crt": read("accounts-ca", r"ca\.crt")})
result = subprocess.run(["sudo", "-n", "kubectl", "apply", "--server-side", "-f", "-"],
                        input=json.dumps(secret).encode(), capture_output=True)
if result.returncode:
    raise SystemExit("Could not provision database connection")
print("Provisioned First Contact database access")
