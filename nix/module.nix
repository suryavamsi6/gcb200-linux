{
  lib,
  pkgs,
  config,
  ...
}:
let
  cfg = config.services.gcb200;
  py = pkgs.python3.withPackages (ps: [ ps.pyserial ]);
  pkg = pkgs.writeShellApplication {
    name = "gcb200";
    runtimeInputs = [ py ];
    text = ''
      exec ${py}/bin/python3 ${../gcb200.py} "$@"
    '';
  };
  nvidiaEnabled = config.hardware.nvidia.enabled or false;
in
{
  options.services.gcb200 = {
    enable = lib.mkEnableOption "Ant Esports GCB200 GPU-bracket LCD";
    port = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/dev/serial/by-id/usb-Turing_UsbMonitor_USB35INCHIPSV2-if00";
      description = "Serial device. Null means auto-detect 1a86:5722 / USB35INCHIPSV2.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.udev.extraRules = ''
      SUBSYSTEM=="tty", ATTRS{idVendor}=="1a86", ATTRS{idProduct}=="5722", MODE="0660", GROUP="dialout"
    '';

    systemd.services.gcb200 = {
      description = "Ant Esports GCB200 CPU/GPU temperature LCD";
      wantedBy = [ "multi-user.target" ];
      after = lib.optionals nvidiaEnabled [ "nvidia-persistenced.service" ];
      path = lib.optionals nvidiaEnabled [
        (lib.getBin config.hardware.nvidia.package)
      ];
      environment = {
        PYTHONUNBUFFERED = "1";
      }
      // lib.optionalAttrs nvidiaEnabled {
        LD_LIBRARY_PATH = "/run/opengl-driver/lib";
      }
      // lib.optionalAttrs (cfg.port != null) {
        GCB200_PORT = cfg.port;
      };
      serviceConfig = {
        ExecStart = lib.getExe pkg;
        Restart = "always";
        RestartSec = 3;
        DynamicUser = true;
        SupplementaryGroups = [ "dialout" ];
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        NoNewPrivileges = true;
        UMask = "0077";

        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        ProtectProc = "invisible";
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        RemoveIPC = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = [
          "@system-service"
          "~@privileged @resources"
        ];
        SystemCallErrorNumber = "EPERM";

        DevicePolicy = "closed";
        DeviceAllow = [
          "char-ttyACM rw"
          "char-ttyUSB rw"
        ]
        ++ lib.optional nvidiaEnabled "char-nvidia* rw";
      };
    };
  };
}
