# A microphone with the noise taken out of whichever one is in use (RNNoise, through the
# filter chain of PipeWire). `sysdeck --volume noise-cancel` knows it by its name.
{
  "context.modules" = [{
    name = "libpipewire-module-filter-chain";
    args = {
      "node.description" = "Noise cancelling microphone";
      "media.name" = "Noise cancelling microphone";
      "filter.graph".nodes = [{
        type = "ladspa";
        name = "rnnoise";
        plugin = "librnnoise_ladspa";
        label = "noise_suppressor_mono";
        control = { "VAD Threshold (%)" = 50.0; };
      }];
      "audio.position" = [ "MONO" ];
      # What it listens to: the usual microphone, and only while somebody listens to us.
      "capture.props" = {
        "node.name" = "capture.sysdeck_noise_cancel";
        "node.passive" = true;
        "audio.rate" = 48000;
      };
      "playback.props" = {
        "node.name" = "sysdeck_noise_cancel";
        "media.class" = "Audio/Source";
        "audio.rate" = 48000;
        # Never chosen by itself over a real microphone.
        "priority.session" = 100;
      };
    };
  }];
}
