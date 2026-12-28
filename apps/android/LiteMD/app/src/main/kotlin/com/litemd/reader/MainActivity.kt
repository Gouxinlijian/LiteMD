package com.litemd.reader

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.litemd_ffi.coreVersion
import uniffi.litemd_ffi.parseMarkdownJson
import uniffi.litemd_ffi.renderBlocksJson

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface(modifier = Modifier.fillMaxSize()) {
                    val result = remember {
                        runCatching {
                            val documentJson = parseMarkdownJson(
                                "android-smoke",
                                "# 标题\n\nHello **world**\n",
                            )
                            val blocksJson = renderBlocksJson(documentJson, 0u, 1u)
                            Triple(coreVersion(), documentJson, blocksJson)
                        }
                    }
                    Column(
                        modifier = Modifier.fillMaxSize().padding(24.dp),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text("LiteMD", style = MaterialTheme.typography.headlineMedium)
                        Spacer(Modifier.height(12.dp))
                        result.fold(
                            onSuccess = { (version, documentJson, blocksJson) ->
                                Text("core $version")
                                Text("document ${documentJson.length} chars")
                                Text("blocks $blocksJson")
                            },
                            onFailure = { error ->
                                Text("native lib unavailable: ${error.message}")
                            },
                        )
                    }
                }
            }
        }
    }
}
